//! The app icon, drawn in code so there is one source for the window and the executable.

/// RGBA pixels of a square icon: a glossy red record ball in a white ring on a sky-blue gel tile.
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
            let v = (y as f32 + 0.5) / s;
            // Signed distance to a rounded square.
            let r = s * 0.23;
            let (qx, qy) = ((px.abs() - s / 2.0 + r).max(0.0), (py.abs() - s / 2.0 + r).max(0.0));
            let edge = (qx * qx + qy * qy).sqrt() - r;
            let mut c = mix([72.0, 178.0, 244.0], [10.0, 92.0, 180.0], v * 1.4);
            // Green light from below, and the shine across the top half.
            c = mix(c, [120.0, 220.0, 70.0], (v - 0.62) * 1.9);
            let curve = 0.5 - 0.09 * (px / s * 2.0).powi(2);
            if v < curve {
                c = mix(c, WHITE, 0.5 - 0.6 * v);
            }
            c = mix(c, WHITE, 0.45 * cover((edge + s * 0.035).abs() - s * 0.012));
            let d = (px * px + py * py).sqrt();
            c = mix(c, WHITE, 0.96 * cover((d - s * 0.31).abs() - s * 0.042));
            let ball = s * 0.205;
            let depth = (py / ball + 1.0) / 2.0;
            let mut red = mix([246.0, 70.0, 74.0], [170.0, 8.0, 24.0], depth * 1.5);
            red = mix(red, [255.0, 120.0, 110.0], (depth - 0.65) * 1.6);
            let cap = ((px / (ball * 0.68)).powi(2) + ((py + ball * 0.45) / (ball * 0.42)).powi(2)).sqrt() - 1.0;
            red = mix(red, WHITE, 0.62 * cover(cap * ball * 0.42) * (1.0 - depth));
            c = mix(c, red, cover(d - ball));
            out.extend(c.map(|v| v.round() as u8));
            out.push((cover(edge) * 255.0).round() as u8);
        }
    }
    out
}
