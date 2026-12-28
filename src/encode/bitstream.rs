//! H.264 and HEVC bitstream helpers: NAL splitting and MP4 decoder configuration records.

use crate::model::Codec;

/// Iterates over NAL units in an Annex B stream, without start codes.
pub fn nals(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut pos = next_start(data, 0).map(|(_, end)| end);
    std::iter::from_fn(move || {
        let start = pos?;
        let (end, next) = match next_start(data, start) {
            Some((s, e)) => (s, Some(e)),
            None => (data.len(), None),
        };
        pos = next;
        let mut nal = &data[start..end];
        // Zero bytes before the next start code are padding, not NAL content.
        while let [rest @ .., 0] = nal {
            nal = rest;
        }
        Some(nal)
    })
    .filter(|n| !n.is_empty())
}

/// Finds the next `00 00 01`, returning where it begins and where the NAL after it begins.
fn next_start(data: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i + 3 <= data.len() {
        // The third byte decides how far we can skip.
        match data[i + 2] {
            0 => i += 1,
            1 if data[i] == 0 && data[i + 1] == 0 => return Some((i, i + 3)),
            _ => i += 3,
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nal {
    Vps,
    Sps,
    Pps,
    Delimiter,
    Other,
}

fn classify(codec: Codec, nal: &[u8]) -> Nal {
    match codec {
        Codec::H264 => match nal[0] & 0x1f {
            7 => Nal::Sps,
            8 => Nal::Pps,
            9 => Nal::Delimiter,
            _ => Nal::Other,
        },
        Codec::Hevc => match (nal[0] >> 1) & 0x3f {
            32 => Nal::Vps,
            33 => Nal::Sps,
            34 => Nal::Pps,
            35 => Nal::Delimiter,
            _ => Nal::Other,
        },
    }
}

/// Converts an Annex B access unit to length-prefixed NALs. Parameter sets and delimiters are
/// dropped because MP4 stores the former in the sample description.
pub fn to_length_prefixed(codec: Codec, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    for nal in nals(data).filter(|n| classify(codec, n) == Nal::Other) {
        out.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        out.extend_from_slice(nal);
    }
    out
}

/// Whether no other picture needs this one.
pub fn is_disposable(codec: Codec, data: &[u8]) -> bool {
    nals(data).filter(|n| classify(codec, n) == Nal::Other).any(|n| match codec {
        Codec::H264 => matches!(n[0] & 0x1f, 1..=5) && n[0] & 0x60 == 0,
        // Even types below 16 are the ones without followers.
        Codec::Hevc => matches!((n[0] >> 1) & 0x3f, 0 | 2 | 4 | 6 | 8 | 10 | 12 | 14),
    })
}

/// Parameter sets pulled from a stream's first keyframe or the encoder's sequence header.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParameterSets {
    pub vps: Vec<u8>,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
}

impl ParameterSets {
    pub fn find(codec: Codec, data: &[u8]) -> Option<Self> {
        let mut out = Self::default();
        for nal in nals(data) {
            let slot = match classify(codec, nal) {
                Nal::Vps => &mut out.vps,
                Nal::Sps => &mut out.sps,
                Nal::Pps => &mut out.pps,
                _ => continue,
            };
            if slot.is_empty() {
                *slot = nal.to_vec();
            }
        }
        let complete = out.sps.len() >= 4 && !out.pps.is_empty() && (codec == Codec::H264 || !out.vps.is_empty());
        complete.then_some(out)
    }

    /// Payload of the `avcC` or `hvcC` box.
    pub fn config_record(&self, codec: Codec) -> Vec<u8> {
        match codec {
            Codec::H264 => self.avcc(),
            Codec::Hevc => self.hvcc(),
        }
    }

    fn avcc(&self) -> Vec<u8> {
        let mut v = vec![1, self.sps[1], self.sps[2], self.sps[3], 0xff, 0xe1];
        v.extend_from_slice(&(self.sps.len() as u16).to_be_bytes());
        v.extend_from_slice(&self.sps);
        v.push(1);
        v.extend_from_slice(&(self.pps.len() as u16).to_be_bytes());
        v.extend_from_slice(&self.pps);
        if matches!(self.sps[1], 100 | 110 | 122 | 144) {
            // 4:2:0, 8-bit luma, 8-bit chroma, no SPS extensions.
            v.extend_from_slice(&[0xfd, 0xf8, 0xf8, 0]);
        }
        v
    }

    fn hvcc(&self) -> Vec<u8> {
        let sps = unescape(&self.sps);
        // Byte 2 holds the sub-layer count; the 12-byte profile/tier/level block follows it.
        let layers = (sps.get(2).copied().unwrap_or(1) >> 1) & 7;
        let nested = sps.get(2).copied().unwrap_or(1) & 1;
        let mut ptl = [0u8; 12];
        if let Some(src) = sps.get(3..15) {
            ptl.copy_from_slice(src);
        }
        let mut v = vec![1];
        v.extend_from_slice(&ptl);
        // 4:2:0, then the bits above eight. The second profile is the one with ten.
        let depth = if ptl[0] & 0x1f == 2 { 0xfa } else { 0xf8 };
        v.extend_from_slice(&[0xf0, 0, 0xfc, 0xfd, depth, depth, 0, 0]);
        v.push(((layers + 1) << 3) | (nested << 2) | 3);
        v.push(3);
        for (kind, nal) in [(32u8, &self.vps), (33, &self.sps), (34, &self.pps)] {
            v.push(0x80 | kind);
            v.extend_from_slice(&1u16.to_be_bytes());
            v.extend_from_slice(&(nal.len() as u16).to_be_bytes());
            v.extend_from_slice(nal);
        }
        v
    }
}

/// Removes emulation prevention bytes (`00 00 03` becomes `00 00`).
fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &b in nal {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_three_and_four_byte_start_codes() {
        let s = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 0, 9];
        let v: Vec<_> = nals(&s).collect();
        assert_eq!(v, [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 0, 9]]);
        assert_eq!(nals(&[1, 2, 3]).count(), 0);
        assert_eq!(nals(&[]).count(), 0);
    }

    #[test]
    fn length_prefix_drops_parameter_sets() {
        let s = [0, 0, 0, 1, 9, 0x10, 0, 0, 0, 1, 0x67, 1, 0, 0, 1, 0x65, 7, 8];
        assert_eq!(to_length_prefixed(Codec::H264, &s), [0, 0, 0, 3, 0x65, 7, 8]);
    }

    #[test]
    fn avcc_layout() {
        let s = [0, 0, 1, 0x67, 100, 0, 51, 0xaa, 0, 0, 1, 0x68, 0xee];
        let c = ParameterSets::find(Codec::H264, &s).unwrap().config_record(Codec::H264);
        assert_eq!(c, [1, 100, 0, 51, 0xff, 0xe1, 0, 5, 0x67, 100, 0, 51, 0xaa, 1, 0, 2, 0x68, 0xee, 0xfd, 0xf8, 0xf8, 0]);
    }

    #[test]
    fn hvcc_reads_profile_through_emulation_bytes() {
        // Profile block is 01 60 00 00 03(removed) 00 90 00 00 03(removed) 00 00 ..
        let sps = [0x42, 1, 1, 1, 0x60, 0, 0, 3, 0, 0x90, 0, 0, 3, 0, 0, 3, 0, 153, 0xa0];
        let mut s = vec![0, 0, 1, 0x40, 1, 5, 0, 0, 1];
        s.extend(sps);
        s.extend([0, 0, 1, 0x44, 1, 7]);
        let c = ParameterSets::find(Codec::Hevc, &s).unwrap().config_record(Codec::Hevc);
        assert_eq!(c[..13], [1, 1, 0x60, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 153]);
        assert_eq!(c[22], 3);
        assert!(ParameterSets::find(Codec::Hevc, &s[6..]).is_none());
    }
}
