//! Scenery, glass and knobs.
//!
//! Everything is plain vertex-colored geometry. It is built only when the interface changes,
//! needs no textures, and stands still, so it costs next to nothing between changes.

use super::theme::{Palette, Scene, fade, hex, mix, readable_on};
use egui::{Color32, Mesh, Painter, Pos2, Rect, Shadow, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

const WHITE: Color32 = Color32::WHITE;
const CLEAR: Color32 = Color32::TRANSPARENT;

/// A rounded rectangle filled with a vertical gradient. Stops run from 0 (top) to 1 (bottom).
pub fn rounded(p: &Painter, r: Rect, radius: f32, stops: &[(f32, Color32)]) {
    p.add(rounded_shape(p.pixels_per_point(), r, radius, stops));
}

pub fn rounded_shape(scale: f32, r: Rect, radius: f32, stops: &[(f32, Color32)]) -> Shape {
    if !r.is_positive() {
        return Shape::Noop;
    }
    let radius = radius.min(r.height() / 2.0).min(r.width() / 2.0);
    let soft = 0.5 / scale;
    let at = |y: f32| {
        let t = (y - r.top()) / r.height();
        let i = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len() - 1);
        let (b, a) = (stops[i], stops[i.saturating_sub(1)]);
        if b.0 <= a.0 { b.1 } else { mix(a.1, b.1, ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)) }
    };
    // Rows of the left edge: height, inset from the side, outward normal, color.
    let mut rows: Vec<(f32, f32, Vec2, Color32)> = Vec::new();
    let n = (radius / 3.0).clamp(8.0, 48.0) as usize;
    for i in 0..=n {
        let (s, c) = (i as f32 / n as f32 * PI / 2.0).sin_cos();
        let y = radius * (1.0 - c);
        rows.push((r.top() + y, radius * (1.0 - s), vec2(-s, -c), CLEAR));
        rows.push((r.bottom() - y, radius * (1.0 - s), vec2(-s, c), CLEAR));
    }
    for s in stops {
        let y = r.top() + s.0 * r.height();
        // Rows inside the corners follow the curve.
        let d = (y - r.top()).min(r.bottom() - y);
        let (inset, normal) = if d < radius {
            let k = (radius - d) / radius;
            let x = (1.0 - k * k).max(0.0).sqrt();
            (radius * (1.0 - x), vec2(-x, if y < r.center().y { -k } else { k }))
        } else {
            (0.0, vec2(-1.0, 0.0))
        };
        rows.push((y, inset, normal, CLEAR));
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    for row in &mut rows {
        row.3 = at(row.0);
    }
    let mut m = Mesh::default();
    for (y, inset, n, c) in &rows {
        let (l, rt) = (pos2(r.left() + inset, *y), pos2(r.right() - inset, *y));
        let nr = vec2(-n.x, n.y);
        m.colored_vertex(l + *n * soft, CLEAR);
        m.colored_vertex(l - *n * soft, *c);
        m.colored_vertex(rt - nr * soft, *c);
        m.colored_vertex(rt + nr * soft, CLEAR);
    }
    let last = rows.len() as u32 - 1;
    for i in 0..last {
        for k in 0..3 {
            quad(&mut m, i * 4 + k, i * 4 + k + 1, i * 4 + k + 4, i * 4 + k + 5);
        }
    }
    // Soft top and bottom edges.
    quad(&mut m, 0, 3, 1, 2);
    quad(&mut m, last * 4, last * 4 + 3, last * 4 + 1, last * 4 + 2);
    Shape::mesh(m)
}

fn quad(m: &mut Mesh, a: u32, b: u32, c: u32, d: u32) {
    m.add_triangle(a, b, c);
    m.add_triangle(b, c, d);
}

/// A disc whose color depends on the distance from its center. Stops run from 0 to 1.
fn radial(p: &Painter, center: Pos2, radius: f32, stops: &[(f32, Color32)]) {
    let n = ((radius * 0.9) as u32).clamp(20, 72);
    let mut m = Mesh::default();
    for (t, c) in stops {
        for i in 0..n {
            m.colored_vertex(center + Vec2::angled(i as f32 / n as f32 * TAU) * radius * *t, *c);
        }
    }
    for s in 0..stops.len() as u32 - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            quad(&mut m, s * n + i, s * n + j, s * n + n + i, s * n + n + j);
        }
    }
    p.add(Shape::mesh(m));
}

pub fn glow(p: &Painter, center: Pos2, radius: f32, c: Color32) {
    let stops: Vec<_> = (0..=6).map(|i| i as f32 / 6.0).map(|t| (t, fade(c, (1.0 - t) * (1.0 - t)))).collect();
    radial(p, center, radius, &stops);
}

/// A band between two edges, given for t from 0 to 1, with soft borders.
fn band(p: &Painter, edges: impl Fn(f32) -> (Pos2, Pos2), color: impl Fn(f32) -> (Color32, Color32)) {
    const N: u32 = 56;
    let mut m = Mesh::default();
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let ((a, b), (ca, cb)) = (edges(t), color(t));
        let out = (a - b).normalized();
        m.colored_vertex(a + out, CLEAR);
        m.colored_vertex(a, ca);
        m.colored_vertex(b, cb);
        m.colored_vertex(b - out, CLEAR);
        if i < N {
            for k in 0..3 {
                quad(&mut m, i * 4 + k, i * 4 + k + 1, i * 4 + k + 4, i * 4 + k + 5);
            }
        }
    }
    p.add(Shape::mesh(m));
}

/// Draws the scenery behind everything.
pub fn backdrop(p: &Painter, r: Rect, c: &Palette) {
    let base = [(0.0, c.bg0), (1.0, c.bg1)];
    rounded(p, r.expand(1.0), 0.0, &base);
    let show = c.look.scenery;
    if show > 0.0 {
        scenery(p, r, c);
        if show < 1.0 {
            rounded(p, r.expand(1.0), 0.0, &base.map(|(t, k)| (t, fade(k, 1.0 - show))));
        }
    }
}

fn scenery(p: &Painter, r: Rect, c: &Palette) {
    let (w, h) = (r.width(), r.height());
    let at = |x: f32, y: f32| r.min + vec2(x * w, y * h);
    // Small details shrink along in the theme previews.
    let unit = (h / 860.0).min(1.3);
    // Lines and dots, strong enough to see and too weak to read as content.
    let faint = |a: f32| fade(mix(c.text, c.accent, 0.4), a * if c.dark { 1.0 } else { 1.25 });
    // A wide ribbon crossing the window.
    let silk = |y: f32, swing: f32, phase: f32, thick: f32, a: Color32, b: Color32| {
        band(
            p,
            |t| {
                let mid = y + swing * (t * PI * 1.7 + phase).sin();
                let half = thick * (0.35 + 0.65 * (t * PI * 1.2 + phase * 0.7).sin().abs());
                (at(t, mid - half), at(t, mid + half))
            },
            |t| (mix(a, b, t), fade(mix(a, b, t), 0.12)),
        );
    };
    // Everything below a gentle curve.
    let swell = |y: f32, rise: f32, phase: f32, top: Color32, bottom: Color32| {
        band(p, |t| (at(t, y - rise * (t * PI * 1.25 + phase).sin()), at(t, 1.02)), |_| (top, bottom));
    };
    match c.look.scene {
        Scene::Plain => {}
        Scene::Glow => {
            let k = if c.dark { 0.26 } else { 0.16 };
            glow(p, at(0.96, 0.0), h * 0.95, fade(c.accent, k));
            glow(p, at(0.02, 1.0), h * 0.8, fade(c.accent2, k * 0.7));
        }
        Scene::Mesh => {
            let k = if c.dark { 0.34 } else { 0.26 };
            glow(p, at(0.1, 0.08), h * 0.9, fade(c.accent2, k));
            glow(p, at(0.92, 0.3), h * 0.95, fade(c.accent, k));
            glow(p, at(0.45, 1.05), h * 0.9, fade(mix(c.accent, c.accent2, 0.5), k * 0.8));
        }
        Scene::Waves => {
            let k = if c.dark { 1.0 } else { 0.8 };
            glow(p, at(0.8, 0.0), h * 0.9, fade(mix(c.accent, WHITE, 0.3), 0.2 * k));
            swell(0.72, 0.07, 0.3, fade(c.accent, 0.1 * k), fade(c.accent, 0.02 * k));
            swell(0.82, 0.06, 2.0, fade(c.accent, 0.13 * k), fade(c.accent, 0.03 * k));
            swell(0.91, 0.05, 3.9, fade(c.accent2, 0.15 * k), fade(c.accent2, 0.05 * k));
        }
        Scene::Sky => {
            glow(p, at(0.9, 0.0), h * 0.9, fade(WHITE, 0.6));
            silk(0.34, 0.08, 0.5, 0.06, fade(WHITE, 0.22), fade(WHITE, 0.05));
            swell(0.84, 0.07, 2.2, fade(mix(c.accent2, WHITE, 0.4), 0.8), fade(mix(c.accent2, WHITE, 0.2), 0.8));
            swell(0.92, 0.07, 0.2, mix(c.accent2, WHITE, 0.16), mix(c.accent2, Color32::BLACK, 0.14));
        }
        Scene::Ribbon => {
            glow(p, at(0.9, 0.95), h * 0.8, fade(c.accent, 0.2));
            silk(0.36, 0.14, 0.2, 0.09, fade(c.accent2, 0.2), fade(c.accent, 0.08));
            silk(0.68, 0.14, 1.6, 0.11, fade(c.accent, 0.1), fade(c.accent2, 0.18));
        }
        Scene::Beams => {
            // Light fanning out from a bright center, over deep blue.
            let heart = at(0.46, 0.46);
            glow(p, heart, w * 0.62, fade(mix(c.accent2, WHITE, 0.3), 0.55));
            let reach = w.hypot(h);
            for (angle, spread, a) in [(-2.4, 0.12, 0.1), (-1.2, 0.1, 0.08), (-0.5, 0.14, 0.1), (0.6, 0.12, 0.08), (2.6, 0.1, 0.08)] {
                let ray = |t: f32, side: f32| heart + Vec2::angled(angle + spread * side) * (0.04 + t * 0.75) * reach;
                band(p, |t| (ray(t, -1.0), ray(t, 1.0)), |t| {
                    let k = fade(WHITE, a * (1.0 - t) * (t * 5.0).min(1.0));
                    (k, fade(k, 0.3))
                });
            }
        }
        Scene::Slant => {
            let k = if c.dark { 1.0 } else { 0.8 };
            let plane = |from: f32, wide: f32, color: Color32| {
                let lean = 0.42 * h;
                let points = [(from, 0.0, lean), (from + wide, 0.0, lean), (from + wide, 1.0, -lean), (from, 1.0, -lean)];
                let mut m = Mesh::default();
                for (i, (x, y, dx)) in points.into_iter().enumerate() {
                    m.colored_vertex(at(x, y) + vec2(dx, 0.0), fade(color, if i < 2 { 1.0 } else { 0.35 }));
                }
                m.add_triangle(0, 1, 2);
                m.add_triangle(0, 2, 3);
                p.with_clip_rect(p.clip_rect().intersect(r)).add(Shape::mesh(m));
            };
            plane(0.52, 0.2, fade(c.accent2, 0.08 * k));
            plane(0.72, 0.5, fade(c.accent, 0.1 * k));
            plane(-0.3, 0.32, fade(c.accent2, 0.06 * k));
        }
        Scene::Grid => {
            let step = 32.0 * unit;
            glow(p, at(0.5, 0.0), h * 0.9, fade(c.accent, 0.08));
            let line = Stroke::new(1.0, faint(0.06));
            for i in 1..(w / step) as usize + 1 {
                p.vline(r.left() + i as f32 * step, r.y_range(), line);
            }
            for i in 1..(h / step) as usize + 1 {
                p.hline(r.x_range(), r.top() + i as f32 * step, line);
            }
        }
        Scene::Dots => {
            let step = 26.0 * unit;
            for y in 0..(h / step) as usize + 1 {
                for x in 0..(w / step) as usize + 1 {
                    let pos = r.min + vec2(x as f32 + 0.5, y as f32 + 0.5) * step;
                    let half = (1.1 * unit).max(0.35);
                    p.rect_filled(Rect::from_center_size(pos, Vec2::splat(half * 2.0)), half, faint(0.2));
                }
            }
        }
        Scene::Contour => {
            glow(p, at(0.9, 0.1), h * 0.8, fade(c.accent, 0.1));
            let clip = p.with_clip_rect(p.clip_rect().intersect(r));
            for (x, y, seed) in [(0.88, 0.2, 0.0f32), (0.1, 0.92, 2.1)] {
                for ring in 1..=9 {
                    let size = h * (0.02 + 0.075 * ring as f32);
                    let points = (0..=90)
                        .map(|i| {
                            let a = i as f32 / 90.0 * TAU;
                            let wobble = 1.0 + 0.1 * (a * 2.0 + seed + ring as f32 * 0.14).sin() + 0.06 * (a * 3.0 - seed * 1.7 + ring as f32 * 0.2).sin();
                            at(x, y) + Vec2::angled(a) * size * wobble * vec2(1.35, 1.0)
                        })
                        .collect();
                    clip.add(Shape::line(points, Stroke::new((1.1 * unit).max(0.5), faint(0.19 * (1.0 - ring as f32 / 12.0)))));
                }
            }
        }
        Scene::Dash => {
            // A bright hall: soft light above, a mirror floor, green light where they meet.
            let horizon = 0.735;
            let sky = Rect::from_min_max(r.min, at(1.0, horizon));
            rounded(p, sky, 0.0, &[(0.0, hex(0xffffff)), (0.45, hex(0xf6f8f4)), (1.0, hex(0xdde4d8))]);
            glow(&p.with_clip_rect(p.clip_rect().intersect(sky)), at(0.79, 0.45), h * 0.95, fade(c.accent2, 0.3));
            let floor = Rect::from_min_max(at(0.0, horizon), r.max);
            rounded(p, floor, 0.0, &[(0.0, hex(0xc9d2c4)), (0.3, hex(0xdbe2d7)), (1.0, hex(0xf3f6f1))]);
            glow(&p.with_clip_rect(p.clip_rect().intersect(floor)), at(0.79, horizon), h * 0.6, fade(c.accent2, 0.32));
        }
        Scene::Horizon => {
            // A perspective grid under a low light.
            let level = 0.68;
            glow(p, at(0.5, level), h * 0.8, fade(c.accent, 0.34));
            let floor = Rect::from_min_max(at(0.0, level), r.max);
            rounded(p, floor, 0.0, &[(0.0, mix(c.bg1, Color32::BLACK, 0.4)), (1.0, c.bg1)]);
            let clip = p.with_clip_rect(p.clip_rect().intersect(floor));
            let line = |a: f32| Stroke::new((1.1 * unit).max(0.5), fade(c.accent2, a));
            for i in 0..=9 {
                let t = (i as f32 / 9.0).powi(2);
                clip.hline(r.x_range(), floor.top() + floor.height() * t, line(0.4 - 0.15 * t));
            }
            for i in -14..=14 {
                let x = i as f32 / 14.0;
                clip.line_segment([pos2(r.center().x + x * w * 0.55, floor.top()), pos2(r.center().x + x * w * 2.2, floor.bottom())], line(0.22));
            }
        }
        Scene::Scan => {
            glow(p, at(0.5, 0.4), w * 0.6, fade(c.accent, 0.12));
            let mut y = r.top();
            while y < r.bottom() {
                p.hline(r.x_range(), y, Stroke::new(1.0, fade(c.accent, 0.05)));
                y += 4.0;
            }
        }
        Scene::Stars => {
            glow(p, at(0.75, 0.25), h * 0.9, fade(c.accent, 0.3));
            glow(p, at(0.15, 0.9), h * 0.8, fade(c.accent2, 0.18));
            for i in 0..60u32 {
                let n = |k: u32| ((i * k + 11) % 199) as f32 / 199.0;
                p.circle_filled(at(n(67), n(113)), (0.5 + 0.9 * n(29).powi(4)) * unit.max(0.6), fade(WHITE, 0.2 + 0.4 * n(41)));
            }
        }
    }
}

/// How far a panel hides what is behind it.
pub const GLASS: f32 = 0.86;
/// The shine on the top edge of a dark panel. Light panels are nearly white already.
pub const SHINE: f32 = 0.1;

pub fn glass_shapes(scale: f32, c: &Palette, r: Rect, radius: f32, lit: f32) -> Vec<Shape> {
    let depth = Color32::from_black_alpha(if c.dark { 80 } else { 30 });
    let shadow = Shadow { offset: [0, 3], blur: 14, spread: 0, color: depth };
    let body = |k: Color32| fade(k, if c.look.solid { 1.0 } else { GLASS });
    let mut out = vec![shadow.as_shape(r, radius).into(), rounded_shape(scale, r, radius, &[(0.0, body(c.panel)), (1.0, body(c.panel))])];
    if lit > 0.0 && c.look.gloss > 0.0 {
        // Light that fades out below the title, with no hard edge.
        let g = c.look.gloss;
        let end = (lit * 1.6 / r.height()).min(1.0);
        let light = fade(WHITE, if c.dark { SHINE * g } else { 0.8 * g });
        out.push(rounded_shape(scale, r, radius, &[(0.0, light), (end, CLEAR), (1.0, CLEAR)]));
    }
    let edge = Stroke::new(1.0, mix(c.border, c.accent, 0.18));
    out.push(Shape::Rect(egui::epaint::RectShape::stroke(r, radius, edge, StrokeKind::Inside)));
    let inner = Stroke::new(1.0, fade(WHITE, if c.dark { 0.05 } else { 0.6 }));
    out.push(Shape::Rect(egui::epaint::RectShape::stroke(r.shrink(1.0), (radius - 1.0).max(0.0), inner, StrokeKind::Inside)));
    out
}

/// A color with a little light from above. The part behind the label never gets closer to the ink than the color itself.
pub fn gel_stops(color: Color32, ink: Color32, gloss: f32) -> [(f32, Color32); 4] {
    let (up, down) = (|t| mix(color, WHITE, t * gloss), |t| mix(color, Color32::BLACK, t * gloss));
    if ink == WHITE {
        [(0.0, up(0.16)), (0.35, color), (0.65, color), (1.0, down(0.14))]
    } else {
        [(0.0, up(0.3)), (0.35, up(0.08)), (0.65, color), (1.0, color)]
    }
}

/// A button face in a color. `lift` brightens it on hover, `press` darkens it.
#[allow(clippy::too_many_arguments)]
pub fn gel(p: &Painter, c: &Palette, r: Rect, radius: f32, color: Color32, lift: f32, press: f32, alpha: f32) {
    let ink = readable_on(color);
    let base = mix(mix(color, ink, 0.07 * lift), Color32::BLACK, 0.12 * press);
    let stops = gel_stops(base, ink, c.look.gloss).map(|(t, k)| (t, fade(k, alpha)));
    rounded(p, r, radius, &stops);
    p.rect_stroke(r, radius, Stroke::new(1.0, fade(mix(color, Color32::BLACK, 0.22), alpha)), StrokeKind::Inside);
}

/// A quiet button face.
pub fn soft_shapes(scale: f32, c: &Palette, r: Rect, radius: f32, lift: f32, press: f32, alpha: f32) -> Vec<Shape> {
    let k = mix(c.raised, c.hover, lift.max(press));
    let g = c.look.gloss;
    let top = mix(k, WHITE, if c.dark { 0.06 } else { 0.8 } * g);
    let edge = mix(c.border, c.accent, 0.1 + 0.5 * lift);
    vec![
        rounded_shape(scale, r, radius, &[(0.0, fade(top, alpha)), (1.0, fade(k, alpha))]),
        Shape::Rect(egui::epaint::RectShape::stroke(r, radius, Stroke::new(1.0, fade(edge, alpha)), StrokeKind::Inside)),
    ]
}

/// A round knob.
pub fn orb(p: &Painter, center: Pos2, r: f32, color: Color32, alpha: f32) {
    let around = Rect::from_center_size(center, Vec2::splat(r * 2.0));
    let shadow = Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha((70.0 * alpha) as u8) };
    p.add(shadow.as_shape(around, r));
    rounded(p, around, r, &[(0.0, mix(color, WHITE, 0.14)), (1.0, mix(color, Color32::BLACK, 0.08))].map(|(t, k)| (t, fade(k, alpha))));
    p.circle_stroke(center, r - 0.5, Stroke::new(1.0, fade(mix(color, Color32::BLACK, 0.3), 0.7 * alpha)));
}

/// A recessed track.
pub fn groove(p: &Painter, c: &Palette, r: Rect, radius: f32, alpha: f32) {
    let base = c.well();
    rounded(p, r, radius, &[(0.0, fade(mix(base, Color32::BLACK, if c.dark { 0.2 } else { 0.06 }), alpha)), (0.45, fade(base, alpha)), (1.0, fade(base, alpha))]);
    p.rect_stroke(r, radius, Stroke::new(1.0, fade(c.border, alpha)), StrokeKind::Inside);
}

/// The highlight behind a selected or hovered list row.
pub fn row_light(p: &Painter, c: &Palette, r: Rect, hover: f32, on: f32) {
    let a = (hover * 0.45 + on).min(1.0);
    if a <= 0.0 {
        return;
    }
    let k = c.look.corner.min(7.0);
    rounded(p, r, k, &[(0.0, fade(c.accent, 0.2 * a)), (1.0, fade(c.accent, 0.2 * a))]);
    p.rect_stroke(r, k, Stroke::new(1.0, fade(c.accent, 0.4 * a)), StrokeKind::Inside);
}
