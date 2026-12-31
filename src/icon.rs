//! The app icon, drawn in code so there is one source for the window and the executable.

/// RGBA pixels of a square icon: a white record mark on a dark blue tile.
pub fn render(n: usize) -> Vec<u8> {
    type Rgb = [f32; 3];
    const WHITE: Rgb = [255.0; 3];
    let s = n as f32;
    let cover = |d: f32| (0.5 - d).clamp(0.0, 1.0);
    let mix = |a: Rgb, b: Rgb, t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let mut out = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = (x as f32 + 0.5 - s / 2.0, y as f32 + 0.5 - s / 2.0);
            // Signed distance to a rounded square.
            let r = s * 0.225;
            let (qx, qy) = ((px.abs() - s / 2.0 + r).max(0.0), (py.abs() - s / 2.0 + r).max(0.0));
            let edge = (qx * qx + qy * qy).sqrt() - r;
            let mut c = mix([46.0, 98.0, 236.0], [22.0, 46.0, 140.0], (px + py) / s * 0.62 + 0.5);
            // Four arcs around a dot, like a viewfinder. At small sizes the lines keep their strength.
            let d = (px * px + py * py).sqrt();
            let half = (s * 0.036).max(0.85);
            // Too small for gaps: a plain ring reads better.
            let gap = if n < 32 { half } else { px.abs().min(py.abs()) - s * 0.085 };
            let ring = ((d - s * 0.29).abs() - half).max(-gap);
            c = mix(c, WHITE, cover(ring));
            c = mix(c, [255.0, 74.0, 74.0], cover(d - s * 0.165));
            out.extend(c.map(|v| v.round() as u8));
            out.push((cover(edge) * 255.0).round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// With KESTREL_SHOTS set to a folder, saves the icon at its usual sizes to look at.
    #[test]
    fn sheet() {
        assert_eq!(super::render(16).len(), 16 * 16 * 4);
        let Ok(dir) = std::env::var("KESTREL_SHOTS") else { return };
        let (w, h) = (480, 256);
        let mut px = vec![egui::Color32::from_gray(0x80); w * h];
        let mut left = 0;
        for n in [256, 64, 48, 32, 24, 16] {
            for (i, c) in super::render(n).chunks(4).enumerate() {
                let at = &mut px[(i / n) * w + left + i % n];
                *at = at.blend(egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
            }
            left += n + 6;
        }
        crate::ui::art::tests::save(&format!("{dir}/app-icon.bmp"), w, h, &px);
    }
}
