//! Still images, decoded by the codecs built into Windows.

use super::{Source, Status};
use crate::{
    engine::compositor::{Frame, Mode},
    gpu::Gpu,
};
use parking_lot::Mutex;
use std::{path::PathBuf, sync::Arc};
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::{Direct3D11::D3D11_BIND_SHADER_RESOURCE, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Imaging::*},
        System::Com::*,
    },
    core::{HSTRING, Result},
};

pub struct ImageSource {
    slot: Arc<Mutex<Option<Result<Frame>>>>,
    frame: Option<Result<Frame>>,
}

impl ImageSource {
    pub fn new(gpu: &Gpu, path: PathBuf) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let (gpu, out) = (gpu.clone(), slot.clone());
        std::thread::spawn(move || {
            let frame = load(&gpu, &path);
            *out.lock() = Some(frame);
        });
        Self { slot, frame: None }
    }
}

impl Source for ImageSource {
    fn poll(&mut self) -> bool {
        if self.frame.is_none() {
            self.frame = self.slot.lock().take();
            return self.frame.is_some();
        }
        false
    }
    fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()?.as_ref().ok()
    }
    fn status(&self) -> Status {
        match &self.frame {
            None => Status::Starting,
            Some(Ok(_)) => Status::Live,
            Some(Err(_)) => Status::Waiting("Image could not be opened".into()),
        }
    }
}

pub(crate) fn wic() -> Result<IWICImagingFactory> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

pub fn load(gpu: &Gpu, path: &std::path::Path) -> Result<Frame> {
    unsafe {
        let wic = wic()?;
        let decoder = wic.CreateDecoderFromFilename(
            &HSTRING::from(path.as_os_str()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let source = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        source.GetSize(&mut w, &mut h)?;
        // Larger than the GPU allows, or than any canvas could show: shrink while decoding.
        let scale = (8192.0 / w.max(h) as f64).min(1.0);
        let (sw, sh) = (((w as f64 * scale) as u32).max(1), ((h as f64 * scale) as u32).max(1));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&source, sw, sh, WICBitmapInterpolationModeFant)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0u8; (sw * sh * 4) as usize];
        converter.CopyPixels(std::ptr::null(), sw * 4, &mut pixels)?;
        premultiplied(gpu, &pixels, (sw, sh))
    }
}

pub(super) fn premultiplied(gpu: &Gpu, pixels: &[u8], size: (u32, u32)) -> Result<Frame> {
    let tex =
        gpu.texture(size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_SHADER_RESOURCE, Some((pixels, size.0 * 4)))?;
    let size = (size.0 as f32, size.1 as f32);
    Ok(Frame {
        planes: [Some(gpu.srv(&tex, None)?), None],
        mode: Mode::Premultiplied,
        size,
        texture_size: size,
        color: [0.0; 4],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_bitmap_and_rejects_junk() {
        let gpu = Gpu::new().unwrap();
        let dir = std::env::temp_dir();
        let good = dir.join(format!("kestrel-{}.bmp", std::process::id()));
        // 3x2, 24-bit BMP. Rows are padded to four bytes.
        let mut bmp = b"BM".to_vec();
        for v in [54u32 + 24, 0, 54, 40, 3, 2, 1 | 24 << 16, 0, 24, 0, 0, 0, 0] {
            bmp.extend(v.to_le_bytes());
        }
        bmp.extend([128u8; 24]);
        std::fs::write(&good, bmp).unwrap();
        assert_eq!(load(&gpu, &good).unwrap().size, (3.0, 2.0));
        std::fs::write(&good, b"not an image").unwrap();
        assert!(load(&gpu, &good).is_err());
        std::fs::remove_file(&good).unwrap();
        assert!(load(&gpu, &good).is_err());
    }
}
