//! Saves pictures as PNG with the encoder built into Windows.

use crate::capture::image::wic;
use std::path::Path;
use windows::{
    Win32::{Foundation::GENERIC_WRITE, Graphics::Imaging::*},
    core::{HSTRING, Result},
};

/// Writes tightly packed BGRA rows. `opaque` drops the alpha channel.
pub fn save(path: &Path, size: (u32, u32), pixels: &[u8], opaque: bool) -> Result<()> {
    assert_eq!(pixels.len(), size.0 as usize * size.1 as usize * 4);
    unsafe {
        let wic = wic()?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.SetSize(size.0, size.1)?;
        let mut format = if opaque { GUID_WICPixelFormat24bppBGR } else { GUID_WICPixelFormat32bppBGRA };
        frame.SetPixelFormat(&mut format)?;
        let from = if opaque { GUID_WICPixelFormat32bppBGR } else { GUID_WICPixelFormat32bppPBGRA };
        let bitmap = wic.CreateBitmapFromMemory(size.0, size.1, &from, size.0 * 4, pixels)?;
        // Converts to what the file wants, undoing premultiplied transparency.
        frame.WriteSource(&WICConvertBitmapSource(&format, &bitmap)?, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::Gpu;

    #[test]
    fn a_saved_picture_loads_with_the_same_colors() {
        let p = std::env::temp_dir().join(format!("kestrel-shot-{}.png", std::process::id()));
        let half = [32u8, 0, 128, 128];
        let px: Vec<u8> = [[255u8, 0, 0, 255], half, [0, 0, 255, 255], [9, 8, 7, 255]].concat();
        for opaque in [true, false] {
            save(&p, (2, 2), &px, opaque).unwrap();
            let gpu = Gpu::new().unwrap();
            let f = crate::capture::image::load(&gpu, &p).unwrap();
            assert_eq!(f.size, (2.0, 2.0));
            let view = f.planes[0].as_ref().unwrap();
            let tex: windows::Win32::Graphics::Direct3D11::ID3D11Texture2D =
                windows::core::Interface::cast(&unsafe { view.GetResource().unwrap() }).unwrap();
            let got = gpu.read_back(&tex).unwrap();
            assert_eq!(got[..4], px[..4]);
            assert_eq!(got[8..], px[8..]);
            assert_eq!(got[7], if opaque { 255 } else { 128 });
        }
        std::fs::remove_file(p).unwrap();
    }
}
