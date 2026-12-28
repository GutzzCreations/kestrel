//! Our own AAC-LC encoder for stereo at 44.1 and 48 kHz. The one in Windows stops at 192 kbps.
//!
//! Made for high bitrates: noise is shaped by a simple masking model, then lowered evenly until
//! the bits are used up. Left out are the tools that only help when bits are scarce.

use super::aac_tables::{BOOKS, LONG, SHORT, STEPS};
use std::f32::consts::PI;

const FRAME: usize = 1024;
type Block = [[f32; 2]; FRAME];

/// Windows in a frame of short ones share scale factors two by two.
const GROUPS: usize = 4;
/// What a frame may take at most, as decoders only buffer this much: 6144 bits per channel.
const MAX_BITS: f32 = 12_288.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape {
    Long = 0,
    Start = 1,
    Short = 2,
    Stop = 3,
}

pub struct HighEncoder {
    rate: f32,
    /// Bits per frame on average.
    average: f32,
    /// Bits saved up by easy frames.
    saved: f32,
    /// Noise level of the previous frame, where the search for the next one begins.
    level: f32,
    /// The three newest blocks, oldest first.
    blocks: Vec<Box<Block>>,
    short_next: bool,
    previous: Shape,
    long: Mdct,
    short: Mdct,
    layouts: [Layout; 2],
    bits: Bits,
}

impl HighEncoder {
    pub fn new(kbps: u32, rate: u32) -> Self {
        let r = rate as f32;
        Self {
            rate: r,
            average: (kbps * 1000) as f32 * FRAME as f32 / r,
            saved: 0.0,
            level: -10.0,
            blocks: Vec::new(),
            short_next: false,
            previous: Shape::Long,
            long: Mdct::new(FRAME),
            short: Mdct::new(FRAME / 8),
            layouts: [Layout::long(r), Layout::short(r)],
            bits: Bits::default(),
        }
    }

    /// Takes 1024 samples between -1 and 1. A finished frame holds the block from two calls ago,
    /// and frames count like the ones from Windows: the first decodes to the first block.
    pub fn encode(&mut self, pcm: &Block, sink: impl FnOnce(&[u8])) {
        let mut b = if self.blocks.len() == 3 { self.blocks.remove(0) } else { Box::new([[0.0; 2]; FRAME]) };
        for (o, i) in b.iter_mut().zip(pcm) {
            *o = i.map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) * 32767.0 } else { 0.0 });
        }
        self.blocks.push(b);
        if self.blocks.len() < 2 {
            return;
        }
        let n = self.blocks.len();
        let next = has_attack(&self.blocks[n - 2], &self.blocks[n - 1]);
        let now = std::mem::replace(&mut self.short_next, next);
        if n < 3 {
            return;
        }
        // There is no window that both ends and begins a run of short ones.
        let shape = match (now, next, self.previous == Shape::Short) {
            (true, _, _) | (false, true, true) => Shape::Short,
            (false, true, false) => Shape::Start,
            (false, false, true) => Shape::Stop,
            (false, false, false) => Shape::Long,
        };
        self.previous = shape;
        self.frame(shape);
        sink(&self.bits.bytes);
    }

    fn frame(&mut self, shape: Shape) {
        let layout = &self.layouts[(shape == Shape::Short) as usize];
        let mut ch = [0, 1].map(|c| {
            let mut span = [0.0f32; 2 * FRAME];
            for (o, i) in span.iter_mut().zip(self.blocks[0].iter().chain(self.blocks[1].iter())) {
                *o = i[c];
            }
            Channel::new(transform(shape, &span, &self.long, &self.short), layout)
        });
        let ms = pair(&mut ch, layout);
        ch.iter_mut().for_each(|c| c.prepare(layout));

        // Sudden sounds get a bigger share of what was saved.
        let share = if shape == Shape::Short { 0.7 } else { 0.25 };
        let budget = (self.average + self.saved * share).min(MAX_BITS - 32.0);
        // Below this the noise is under that of 16-bit sound, so more bits would be wasted.
        const BEST: f32 = -60.0;
        let mut cost = |level: f32| -> f32 {
            let gain = 10f32.powf(level / 10.0);
            (ch.iter_mut().map(|c| c.quantize(layout, gain)).sum::<u32>() + 32 + layout.bands() as u32) as f32
        };
        // Finds the lowest noise that fits: first a range around the previous frame, then halving.
        let (mut low, mut high) = (self.level - 1.5, self.level + 1.5);
        while cost(high) > budget && high < 90.0 {
            low = high;
            high += 6.0;
        }
        while low > BEST && cost(low) <= budget {
            high = low;
            low -= 6.0;
        }
        low = low.max(BEST);
        while high - low > 0.25 {
            let middle = (low + high) / 2.0;
            if cost(middle) <= budget { high = middle } else { low = middle }
        }
        cost(high);
        self.level = high;
        self.write(shape, &ch, &ms);
        let used = self.bits.bytes.len() as f32 * 8.0;
        self.saved = (self.saved + self.average - used).clamp(0.0, (MAX_BITS - self.average).max(0.0));
    }

    fn write(&mut self, shape: Shape, ch: &[Channel; 2], ms: &[bool]) {
        let layout = &self.layouts[(shape == Shape::Short) as usize];
        let b = &mut self.bits;
        b.clear();
        b.put(1, 3); // a channel pair
        b.put(0, 4);
        b.put(1, 1); // both share the window
        b.put(0, 1);
        b.put(shape as u32, 2);
        b.put(0, 1); // sine
        if shape == Shape::Short {
            b.put(layout.count as u32, 4);
            b.put(0b101_0101, 7);
        } else {
            b.put(layout.count as u32, 6);
            b.put(0, 1);
        }
        if ms.iter().all(|m| *m) {
            b.put(2, 2);
        } else if ms.iter().any(|m| *m) {
            b.put(1, 2);
            ms.iter().for_each(|m| b.put(*m as u32, 1));
        } else {
            b.put(0, 2);
        }
        ch.iter().for_each(|c| c.write(layout, b));
        b.put(7, 3);
        b.finish();
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }
}

/// Whether the span of two blocks needs short windows: a jump in energy where they would sit.
fn has_attack(a: &Block, b: &Block) -> bool {
    (0..2).any(|c| {
        let x = |i: usize| if i < FRAME { a[i][c] } else { b[i - FRAME][c] };
        let mut energy = [0.0f32; 16];
        for (n, e) in energy.iter_mut().enumerate() {
            // The difference between neighbors leaves out the bass, which moves slowly.
            *e = (n * 128 + 1..(n + 1) * 128).map(|i| (x(i) - x(i - 1)).powi(2)).sum::<f32>() + 1.0;
        }
        (4..13usize).any(|n| {
            let before = energy[n.saturating_sub(4)..n].iter().sum::<f32>() / 4.0;
            energy[n] > 10.0 * before && energy[n] > 2e5
        })
    })
}

/// Where the bands lie once the lines are in the order they are sent.
struct Layout {
    short: bool,
    /// Bands per group.
    count: usize,
    groups: usize,
    /// Start of each band, for all groups in a row, and the end of the last one per group.
    starts: Vec<(usize, usize)>,
    /// Position on the Bark scale.
    bark: Vec<f32>,
    /// Noise per band that nobody can hear.
    floor: Vec<f32>,
    /// How far noise has to stay under the sound in a band.
    ratio: Vec<f32>,
}

impl Layout {
    fn long(rate: f32) -> Self {
        Self::new(rate, LONG, FRAME, 1)
    }
    fn short(rate: f32) -> Self {
        Self::new(rate, SHORT, FRAME / 8, GROUPS)
    }

    fn new(rate: f32, edges: &[u16], lines: usize, groups: usize) -> Self {
        let per_group = FRAME / lines / groups;
        let hz = |line: usize| line as f32 * rate / 2.0 / lines as f32;
        // Nobody hears past 20 kHz.
        let count = edges.iter().position(|e| hz(*e as usize) >= 20_000.0).unwrap_or(edges.len() - 1);
        let mut l = Self { short: groups > 1, count, groups, starts: vec![], bark: vec![], floor: vec![], ratio: vec![] };
        for g in 0..groups {
            for s in 0..count {
                let (a, b) = (edges[s] as usize, edges[s + 1] as usize);
                l.starts.push((g * per_group * lines + a * per_group, g * per_group * lines + b * per_group));
                let khz = hz((a + b) / 2) / 1000.0;
                let bark = 13.0 * (0.76 * khz).atan() + 3.5 * (khz / 7.5).powi(2).atan();
                l.bark.push(bark);
                // The noise that 16-bit sound has anyway.
                l.floor.push(((b - a) * per_group) as f32 * lines as f32 / 3.0);
                l.ratio.push(10f32.powf(-(36.0 - 26.0 * (bark / 24.0).min(1.0)) / 10.0));
            }
        }
        l
    }

    fn bands(&self) -> usize {
        self.starts.len()
    }
}

/// Turns the sound into lines, in the order they are sent.
fn transform(shape: Shape, span: &[f32; 2 * FRAME], long: &Mdct, short: &Mdct) -> [f32; FRAME] {
    let mut out = [0.0; FRAME];
    if shape != Shape::Short {
        let mut x = *span;
        let half = |x: &mut [f32], rising: bool, sharp: bool| {
            for i in 0..FRAME {
                // Distance from the silent side.
                let d = if rising { i } else { FRAME - 1 - i };
                x[i] *= match (sharp, d) {
                    (false, d) => long.window[d],
                    (true, 0..448) => 0.0,
                    (true, 448..576) => short.window[d - 448],
                    (true, _) => 1.0,
                };
            }
        };
        let (a, b) = x.split_at_mut(FRAME);
        half(a, true, shape == Shape::Stop);
        half(b, false, shape == Shape::Start);
        long.run(&x, &mut out);
        return out;
    }
    let mut lines = [[0.0f32; 128]; 8];
    for (w, lines) in lines.iter_mut().enumerate() {
        let mut x = [0.0; 256];
        for (i, x) in x.iter_mut().enumerate() {
            *x = span[448 + w * 128 + i] * short.window[i.min(255 - i)];
        }
        short.run(&x, lines);
    }
    let mut at = 0;
    for pair in lines.chunks(8 / GROUPS) {
        for band in SHORT.windows(2) {
            for l in pair {
                let l = &l[band[0] as usize..band[1] as usize];
                out[at..at + l.len()].copy_from_slice(l);
                at += l.len();
            }
        }
    }
    out
}

struct Channel {
    lines: [f32; FRAME],
    /// Each line to the power of 3/4, which is how they are quantized.
    curved: [f32; FRAME],
    /// Sum of square roots per band, which tells how a step size turns into noise.
    form: Vec<f32>,
    energy: Vec<f32>,
    /// Noise allowed per band.
    allowed: Vec<f32>,
    q: [i16; FRAME],
    /// Step size and codebook per band.
    scale: Vec<u8>,
    books: Vec<u8>,
}

impl Channel {
    fn new(lines: [f32; FRAME], l: &Layout) -> Self {
        let n = l.bands();
        let energy: Vec<f32> = l.starts.iter().map(|(a, b)| lines[*a..*b].iter().map(|v| v * v).sum()).collect();
        let mut allowed = energy.clone();
        for g in allowed.chunks_mut(l.count) {
            // Loud bands hide noise in their neighbors: 10 dB less per Bark going up, 25 going down.
            for i in 1..g.len() {
                g[i] = g[i].max(g[i - 1] * 10f32.powf(l.bark[i - 1] - l.bark[i]));
            }
            for i in (1..g.len()).rev() {
                g[i - 1] = g[i - 1].max(g[i] * 10f32.powf(2.5 * (l.bark[i - 1] - l.bark[i])));
            }
        }
        for (a, r) in allowed.iter_mut().zip(&l.ratio) {
            *a *= r;
        }
        Self {
            lines,
            curved: [0.0; FRAME],
            form: vec![0.0; n],
            energy,
            allowed,
            q: [0; FRAME],
            scale: vec![0; n],
            books: vec![0; n],
        }
    }

    fn prepare(&mut self, l: &Layout) {
        for (c, x) in self.curved.iter_mut().zip(&self.lines) {
            let root = x.abs().sqrt();
            *c = root * root.sqrt();
        }
        for (i, (a, b)) in l.starts.iter().enumerate() {
            self.form[i] = self.lines[*a..*b].iter().map(|v| v.abs().sqrt()).sum();
            self.energy[i] = self.lines[*a..*b].iter().map(|v| v * v).sum();
        }
    }

    /// Quantizes for the allowed noise times `gain`, and returns the bits it takes.
    fn quantize(&mut self, l: &Layout, gain: f32) -> u32 {
        let mut scales = [255i32; 64];
        let mut lowest = 255;
        for (i, (a, b)) in l.starts.iter().enumerate() {
            let noise = (self.allowed[i] * gain).max(l.floor[i]);
            if noise >= self.energy[i] {
                continue;
            }
            let step = (6.75 * noise / self.form[i]).powf(2.0 / 3.0);
            let max = self.curved[*a..*b].iter().fold(0.0f32, |m, v| m.max(*v));
            // No line may go past 8191.
            let least = (max / 8190.0).powf(4.0 / 3.0);
            let s = 100 + (4.0 * step.max(1e-9).log2()).floor() as i32;
            let s = s.max(100 + (4.0 * least.max(1e-9).log2()).ceil() as i32).clamp(0, 254);
            scales[i] = s;
            lowest = lowest.min(s);
        }
        let mut max_q = [0i16; 64];
        for (i, (a, b)) in l.starts.iter().enumerate() {
            if scales[i] == 255 {
                self.q[*a..*b].fill(0);
                continue;
            }
            // Neighbors can only be 60 steps apart.
            let s = scales[i].min(lowest + 60);
            self.scale[i] = s as u8;
            let k = 2f32.powf(-3.0 / 16.0 * (s - 100) as f32);
            let mut most = 0;
            for ((q, c), x) in self.q[*a..*b].iter_mut().zip(&self.curved[*a..*b]).zip(&self.lines[*a..*b]) {
                let v = (c * k + 0.4054).min(8191.0) as i16;
                most = most.max(v);
                *q = if *x < 0.0 { -v } else { v };
            }
            max_q[i] = most;
        }
        let mut bits = 8 + 3;
        for g in 0..l.groups {
            bits += self.choose_books(l, g, &max_q);
        }
        let mut last = (0..l.bands()).find(|i| max_q[*i] > 0).map_or(100, |i| self.scale[i]);
        for ((s, _), most) in self.scale.iter_mut().zip(&self.books).zip(max_q).filter(|((_, b), _)| **b != 0) {
            // Silent bands inside a run have a step size too, but any will do.
            if most == 0 {
                *s = last;
            }
            bits += STEPS[(*s as i32 - last as i32 + 60) as usize].0 as u32;
            last = *s;
        }
        bits
    }

    /// Finds the cheapest codebooks for one group, counting that each change costs a header.
    fn choose_books(&mut self, l: &Layout, group: usize, max_q: &[i16; 64]) -> u32 {
        const NEVER: u32 = 1 << 24;
        let header = if l.short { 7 } else { 9 };
        let first = group * l.count;
        let mut from = [[0u8; 12]; 64];
        let mut cost = [NEVER; 12];
        let mut best = (0u32, 0u8);
        for s in 0..l.count {
            let (a, b) = l.starts[first + s];
            let q = &self.q[a..b];
            let least = match max_q[first + s] {
                0 => 0,
                1 => 1,
                2 => 3,
                3..=4 => 5,
                5..=7 => 7,
                8..=12 => 9,
                _ => 11,
            };
            let mut now = [NEVER; 12];
            for (book, now) in now.iter_mut().enumerate().skip(least) {
                let here = match (book, least) {
                    (0, _) => 0,
                    (_, 0) => (b - a) as u32 / dimension(book) as u32 * BOOKS[book - 1][zero_index(book)].0 as u32,
                    // Far bigger books than needed never pay off.
                    _ if book > least + 4 && book != 11 => continue,
                    _ => count(book, q),
                };
                let (keep, change) = (cost[book], best.0 + header);
                from[s][book] = if s > 0 && keep <= change { book as u8 } else { best.1 };
                *now = (if s > 0 { keep.min(change) } else { change }) + here;
            }
            cost = now;
            let k = (0..12).min_by_key(|k| cost[*k]).unwrap();
            best = (cost[k], k as u8);
        }
        let mut book = best.1;
        for s in (0..l.count).rev() {
            self.books[first + s] = book;
            book = from[s][book as usize];
        }
        // Long runs need a second length field.
        best.0 + if l.short { 6 } else { 10 }
    }

    fn write(&self, l: &Layout, b: &mut Bits) {
        let first = self.scale.iter().zip(&self.books).find(|(_, k)| **k != 0).map_or(100, |(s, _)| *s);
        b.put(first as u32, 8);
        let (bits, most) = if l.short { (3, 7) } else { (5, 31) };
        for g in self.books.chunks(l.count) {
            for run in g.chunk_by(|a, b| a == b) {
                b.put(run[0] as u32, 4);
                let mut n = run.len() as u32;
                while n >= most {
                    b.put(most, bits);
                    n -= most;
                }
                b.put(n, bits);
            }
        }
        let mut last = first as i32;
        for (s, _) in self.scale.iter().zip(&self.books).filter(|(_, k)| **k != 0) {
            let (len, code) = STEPS[(*s as i32 - last + 60) as usize];
            b.put(code, len as u32);
            last = *s as i32;
        }
        b.put(0, 3); // no pulses, noise shaping or gain control
        // Neighboring bands of one book can be written band by band: tuples never cross them.
        for ((x, y), book) in l.starts.iter().zip(&self.books).filter(|(_, k)| **k != 0) {
            put_lines(*book as usize, &self.q[*x..*y], b);
        }
    }
}

/// Sends the sum and difference of the channels where that takes fewer bits.
fn pair(ch: &mut [Channel; 2], l: &Layout) -> Vec<bool> {
    let [left, right] = ch;
    let mut used = vec![false; l.bands()];
    for (i, (a, b)) in l.starts.iter().enumerate() {
        let (mut m, mut s) = (0.0, 0.0);
        for (x, y) in left.lines[*a..*b].iter().zip(&right.lines[*a..*b]) {
            m += ((x + y) * 0.5).powi(2);
            s += ((x - y) * 0.5).powi(2);
        }
        let floor = l.floor[i];
        // Noise of both ends up in both ears.
        let t = left.allowed[i].min(right.allowed[i]).max(floor) * 0.5;
        let need = |e: f32, t: f32| (e / t.max(floor * 0.5)).max(1.0).log2();
        let apart = need(left.energy[i], left.allowed[i]) + need(right.energy[i], right.allowed[i]);
        if need(m, t) + need(s, t) < apart {
            used[i] = true;
            for (x, y) in left.lines[*a..*b].iter_mut().zip(&mut right.lines[*a..*b]) {
                (*x, *y) = ((*x + *y) * 0.5, (*x - *y) * 0.5);
            }
            (left.allowed[i], right.allowed[i]) = (t, t);
        }
    }
    used
}

fn dimension(book: usize) -> usize {
    if book <= 4 { 4 } else { 2 }
}

fn zero_index(book: usize) -> usize {
    if matches!(book, 1 | 2 | 5 | 6) { 40 } else { 0 }
}

/// Place of a tuple in its codebook. Books 1, 2, 5 and 6 include the signs.
#[inline(always)]
fn index(book: usize, t: &[i16]) -> usize {
    let u = |i: usize| t[i].unsigned_abs() as usize;
    let s = |i: usize, by: i16| (t[i] + by) as usize;
    match book {
        1 | 2 => 27 * s(0, 1) + 9 * s(1, 1) + 3 * s(2, 1) + s(3, 1),
        3 | 4 => 27 * u(0) + 9 * u(1) + 3 * u(2) + u(3),
        5 | 6 => 9 * s(0, 4) + s(1, 4),
        7 | 8 => 8 * u(0) + u(1),
        9 | 10 => 13 * u(0) + u(1),
        _ => 17 * u(0).min(16) + u(1).min(16),
    }
}

fn count(book: usize, q: &[i16]) -> u32 {
    let table = BOOKS[book - 1];
    let mut bits: u32 = q.chunks_exact(dimension(book)).map(|t| table[index(book, t)].0 as u32).sum();
    if !matches!(book, 1 | 2 | 5 | 6) {
        bits += q.iter().map(|v| (*v != 0) as u32).sum::<u32>();
    }
    if book == 11 {
        bits += q.iter().map(|v| v.unsigned_abs()).filter(|v| *v >= 16).map(|v| 2 * v.ilog2() - 3).sum::<u32>();
    }
    bits
}

fn put_lines(book: usize, q: &[i16], b: &mut Bits) {
    let table = BOOKS[book - 1];
    for t in q.chunks_exact(dimension(book)) {
        let (len, code) = table[index(book, t)];
        b.put(code as u32, len as u32);
        if !matches!(book, 1 | 2 | 5 | 6) {
            t.iter().filter(|v| **v != 0).for_each(|v| b.put((*v < 0) as u32, 1));
        }
        if book == 11 {
            for v in t.iter().map(|v| v.unsigned_abs() as u32).filter(|v| *v >= 16) {
                let n = v.ilog2();
                b.put((1 << (n - 3)) - 2, n - 3);
                b.put(v - (1 << n), n);
            }
        }
    }
}

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    held: u64,
    n: u32,
}

impl Bits {
    fn clear(&mut self) {
        self.bytes.clear();
        (self.held, self.n) = (0, 0);
    }
    fn put(&mut self, value: u32, bits: u32) {
        self.held = self.held << bits | value as u64;
        self.n += bits;
        while self.n >= 8 {
            self.n -= 8;
            self.bytes.push((self.held >> self.n) as u8);
        }
    }
    fn finish(&mut self) {
        if self.n > 0 {
            self.put(0, 8 - self.n);
        }
    }
}

/// The transform from `2 * n` samples to `n` lines, by way of a complex FFT of a quarter the size.
struct Mdct {
    n: usize,
    /// Rising half of a sine window.
    window: Vec<f32>,
    turn: Vec<(f32, f32)>,
    roots: Vec<(f32, f32)>,
}

impl Mdct {
    fn new(n: usize) -> Self {
        let at = |a: f64| (a.cos() as f32, a.sin() as f32);
        let pi = std::f64::consts::PI;
        Self {
            n,
            window: (0..n).map(|i| (PI * (i as f32 + 0.5) / (2 * n) as f32).sin()).collect(),
            turn: (0..n / 2).map(|i| at(-pi * (i as f64 + 0.125) / n as f64)).collect(),
            roots: (0..n / 4).map(|i| at(-2.0 * pi * i as f64 / (n / 2) as f64)).collect(),
        }
    }

    fn run(&self, x: &[f32], out: &mut [f32]) {
        let (n, h) = (self.n, self.n / 2);
        // Folds the samples over, which leaves a DCT-IV.
        let fold = |i: usize| {
            if i < h { -x[3 * h - 1 - i] - x[3 * h + i] } else { x[i - h] - x[3 * h - 1 - i] }
        };
        let mul = |a: (f32, f32), b: (f32, f32)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let mut z = [(0.0f32, 0.0f32); FRAME / 2];
        let z = &mut z[..h];
        let shift = usize::BITS - h.trailing_zeros();
        for i in 0..h {
            z[i.reverse_bits() >> shift] = mul((fold(2 * i), fold(n - 1 - 2 * i)), self.turn[i]);
        }
        let mut len = 2;
        while len <= h {
            let stride = h / len;
            for part in z.chunks_exact_mut(len) {
                let (a, b) = part.split_at_mut(len / 2);
                for (k, (a, b)) in a.iter_mut().zip(b).enumerate() {
                    let t = mul(*b, self.roots[k * stride]);
                    *b = (a.0 - t.0, a.1 - t.1);
                    *a = (a.0 + t.0, a.1 + t.1);
                }
            }
            len *= 2;
        }
        for (k, z) in z.iter().enumerate() {
            let y = mul(*z, self.turn[k]);
            out[2 * k] = 2.0 * y.0;
            out[n - 1 - 2 * k] = -2.0 * y.1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_matches_its_definition() {
        for n in [128usize, 1024] {
            let x: Vec<f32> = (0..2 * n).map(|i| ((i * i * 7 + i * 13) % 101) as f32 - 50.0).collect();
            let mut fast = vec![0.0; n];
            Mdct::new(n).run(&x, &mut fast);
            for k in (0..n).step_by(37) {
                let term = |i: usize| (std::f64::consts::PI / n as f64 * (i as f64 + 0.5 + n as f64 / 2.0) * (k as f64 + 0.5)).cos();
                let slow = 2.0 * (0..2 * n).map(|i| x[i] as f64 * term(i)).sum::<f64>();
                assert!((slow - fast[k] as f64).abs() < 0.5, "{n} {k}: {slow} {}", fast[k]);
            }
        }
    }

    #[test]
    fn code_tables_are_complete() {
        for (i, t) in BOOKS.iter().enumerate() {
            assert_eq!(t.iter().map(|c| 1u64 << (32 - c.0)).sum::<u64>(), 1 << 32, "book {}", i + 1);
        }
        assert_eq!(STEPS.iter().map(|c| 1u64 << (32 - c.0)).sum::<u64>(), 1 << 32);
    }
}
