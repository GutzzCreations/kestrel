//! Text rendered once with DirectWrite, then drawn like any image.

use super::image::{premultiplied, wic};
use crate::{engine::compositor::Frame, gpu::Gpu};
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Imaging::*,
    },
    core::{HSTRING, Result, w},
};
use windows_numerics::Vector2;

pub fn render(gpu: &Gpu, text: &str, font: &str, size: f32, color: [u8; 4], bold: bool) -> Result<Frame> {
    let size = size.clamp(4.0, 1000.0);
    unsafe {
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let format = dw.CreateTextFormat(
            &HSTRING::from(font),
            None,
            if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let layout = dw.CreateTextLayout(&utf16, &format, 8192.0, 8192.0)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m)?;
        // Italic and decorative glyphs may reach past their advance width.
        let pad = (size * 0.15).ceil();
        let w = ((m.widthIncludingTrailingWhitespace + pad * 2.0).ceil() as u32).clamp(2, 8192);
        let h = ((m.height + pad).ceil() as u32).clamp(2, 8192);

        let wic = wic()?;
        let bitmap = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = d2d.CreateWicBitmapRenderTarget(&bitmap, &D2D1_RENDER_TARGET_PROPERTIES::default())?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let c = color.map(|c| c as f32 / 255.0);
        let brush = target.CreateSolidColorBrush(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] }, None)?;
        target.BeginDraw();
        target.Clear(None);
        target.DrawTextLayout(
            Vector2 { X: pad, Y: pad / 2.0 },
            &layout,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
        target.EndDraw(None, None)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        bitmap.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        premultiplied(gpu, &pixels, (w, h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_follows_the_text() {
        let gpu = Gpu::new().unwrap();
        let r = |t: &str, s| render(&gpu, t, "Segoe UI", s, [255; 4], false).unwrap().size;
        let one = r("Hello", 48.0);
        assert!(one.0 > 90.0 && one.0 < 160.0 && one.1 > 48.0 && one.1 < 90.0, "{one:?}");
        assert!(r("Hello Hello", 48.0).0 > one.0 * 1.8);
        assert!(r("Hello\nHello", 48.0).1 > one.1 * 1.6);
        assert!(r("", 48.0).0 >= 2.0);
    }
}
