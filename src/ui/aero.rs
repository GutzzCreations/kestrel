//! Glass, gel and scenery: the drawing behind the Frutiger Aero and Metro look.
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

fn bubble(p: &Painter, center: Pos2, r: f32, strength: f32) {
    let w = |a: f32| fade(WHITE, a * strength);
    let edge = 1.0 / r;
    radial(p, center, r, &[(0.0, w(0.02)), (0.6, w(0.06)), (0.88, w(0.22)), (1.0 - edge, w(0.55)), (1.0, CLEAR)]);
    // The window reflection, and the light coming through on the far side.
    let shine = Rect::from_center_size(center + vec2(-0.22, -0.5) * r, vec2(0.85, 0.46) * r);
    rounded(p, shine, r, &[(0.0, w(0.85)), (1.0, w(0.08))]);
    glow(p, center + vec2(0.36, 0.5) * r, r * 0.4, w(0.5));
}

/// Draws the scenery behind everything.
pub fn backdrop(p: &Painter, r: Rect, c: &Palette) {
    let (w, h) = (r.width(), r.height());
    let at = |x: f32, y: f32| r.min + vec2(x * w, y * h);
    // Small details shrink along in the theme previews.
    let unit = (h / 860.0).min(1.3);
    rounded(p, r.expand(1.0), 0.0, &[(0.0, c.bg0), (1.0, c.bg1)]);
    let bubbles = |list: &[(f32, f32, f32)], strength: f32| {
        for (x, y, s) in list {
            bubble(p, at(*x, *y), (*s * unit).max(2.5), strength);
        }
    };
    // A wide silk ribbon crossing the window.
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
    match c.look.scene {
        Scene::Plain => {}
        Scene::Meadow => {
            glow(p, at(0.86, 0.02), h * 0.75, fade(WHITE, 0.95));
            for (x, y, s) in [(0.05, 0.2, 0.2), (0.13, 0.17, 0.26), (0.22, 0.22, 0.18), (0.95, 0.42, 0.2), (0.88, 0.45, 0.16)] {
                glow(p, at(x, y), h * s, fade(WHITE, 0.75));
            }
            silk(0.3, 0.1, 0.4, 0.05, fade(WHITE, 0.4), fade(WHITE, 0.1));
            silk(0.42, 0.12, 1.3, 0.035, fade(WHITE, 0.12), fade(WHITE, 0.45));
            let hill = |y: f32, rise: f32, phase: f32, top: Color32, bottom: Color32| {
                band(p, |t| (at(t, y - rise * (t * PI * 1.3 + phase).sin()), at(t, 1.02)), |_| (top, bottom));
            };
            let deep = mix(c.accent2, Color32::from_rgb(0, 70, 20), 0.45);
            hill(0.8, 0.09, 2.2, mix(c.accent2, WHITE, 0.45), c.accent2);
            hill(0.88, 0.1, 0.1, mix(c.accent2, WHITE, 0.2), deep);
            bubbles(&[(0.1, 0.62, 30.0), (0.14, 0.5, 13.0), (0.925, 0.6, 38.0), (0.965, 0.47, 16.0), (0.89, 0.7, 11.0), (0.5, 0.93, 24.0), (0.7, 0.9, 40.0), (0.77, 0.8, 14.0), (0.3, 0.86, 17.0)], 1.0);
        }
        Scene::Harmony => {
            // Beams of light fanning out from a bright center, over deep blue.
            let heart = at(0.46, 0.5);
            glow(p, heart, w * 0.62, fade(mix(c.accent2, WHITE, 0.35), 0.75));
            let reach = w.hypot(h);
            for (angle, spread, a) in [(-2.5, 0.1, 0.2), (-2.05, 0.05, 0.16), (-1.2, 0.09, 0.15), (-0.55, 0.13, 0.2), (0.35, 0.06, 0.14), (0.9, 0.11, 0.16), (2.4, 0.08, 0.14), (3.0, 0.05, 0.12)] {
                let ray = |t: f32, side: f32| heart + Vec2::angled(angle + spread * side) * (0.04 + t * 0.75) * reach;
                band(p, |t| (ray(t, -1.0), ray(t, 1.0)), |t| {
                    let k = fade(WHITE, a * (1.0 - t) * (t * 5.0).min(1.0));
                    (k, fade(k, 0.3))
                });
            }
            silk(0.86, 0.07, 0.3, 0.07, fade(c.accent2, 0.35), fade(WHITE, 0.16));
            silk(0.93, 0.05, 1.6, 0.05, fade(WHITE, 0.14), fade(c.accent2, 0.4));
            glow(p, heart, h * 0.32, fade(WHITE, 0.55));
        }
        Scene::Dash => {
            // A bright hall: soft light above, a mirror floor, green light where they meet.
            let horizon = 0.735;
            let sky = Rect::from_min_max(r.min, at(1.0, horizon));
            let haze = hex(0xdde4d8);
            rounded(p, sky, 0.0, &[(0.0, hex(0xffffff)), (0.45, hex(0xf6f8f4)), (1.0, haze)]);
            // Wide arcs of light, like ripples around a bright button.
            let heart = at(0.79, 0.4);
            glow(p, heart, h * 0.95, fade(c.accent2, 0.42));
            glow(p, at(0.12, horizon), h * 0.55, fade(c.accent2, 0.3));
            for (size, width, a) in [(0.3, 0.05, 0.5), (0.47, 0.022, 0.42), (0.6, 0.075, 0.3), (0.82, 0.03, 0.28), (1.05, 0.1, 0.2)] {
                band(
                    &p.with_clip_rect(p.clip_rect().intersect(sky)),
                    |t| {
                        let v = Vec2::angled(-PI * 1.12 + t * PI * 1.3);
                        (heart + v * h * (size + width), heart + v * h * size)
                    },
                    |t| (fade(WHITE, a * (t * PI).sin()), fade(WHITE, 0.15 * a * (t * PI).sin())),
                );
            }
            let floor = Rect::from_min_max(at(0.0, horizon), r.max);
            rounded(p, floor, 0.0, &[(0.0, hex(0xc3cdbd)), (0.3, hex(0xd9e0d4)), (1.0, hex(0xf3f6f1))]);
            let on_floor = p.with_clip_rect(p.clip_rect().intersect(floor));
            glow(&on_floor, at(0.79, horizon), h * 0.6, fade(c.accent2, 0.5));
            glow(&on_floor, at(0.12, horizon), h * 0.4, fade(c.accent2, 0.4));
            let shine = Rect::from_min_max(at(0.0, horizon) - vec2(0.0, 1.5 * unit), at(1.0, horizon) + vec2(0.0, 1.5 * unit));
            rounded(p, shine, 0.0, &[(0.0, CLEAR), (0.5, fade(WHITE, 0.95)), (1.0, CLEAR)]);
        }
        Scene::Stars => {
            glow(p, at(0.7, 0.32), h * 0.85, fade(c.accent, 0.42));
            glow(p, at(0.82, 0.5), h * 0.5, fade(c.accent2, 0.38));
            glow(p, at(0.18, 0.8), h * 0.75, fade(c.accent2, 0.24));
            glow(p, at(0.3, 0.1), h * 0.5, fade(hex(0x4a7bff), 0.25));
            silk(0.42, 0.18, 0.9, 0.1, fade(c.accent, 0.2), fade(c.accent2, 0.2));
            for i in 0..90u32 {
                let n = |k: u32| ((i * k + 11) % 199) as f32 / 199.0;
                let size = (0.5 + 1.5 * n(29).powi(4)) * unit.max(0.6);
                let place = at(n(67), n(113));
                if i % 11 == 0 {
                    glow(p, place, size * 7.0, fade(mix(WHITE, c.accent2, 0.4), 0.55));
                }
                p.circle_filled(place, size, fade(WHITE, 0.35 + 0.6 * n(41)));
            }
        }
        Scene::Grid => {
            // A banded sun setting behind a perspective grid.
            let sun = at(0.5, 0.52);
            glow(p, sun, h * 0.75, fade(c.accent, 0.45));
            let size = h * 0.3;
            let disc = Rect::from_center_size(sun, Vec2::splat(size * 2.0));
            rounded(p, disc, size, &[(0.0, mix(c.accent2, hex(0xffd84a), 0.8)), (0.6, c.accent), (1.0, c.accent)]);
            for i in 0..6 {
                let y = sun.y + size * (0.05 + i as f32 * 0.13);
                p.rect_filled(Rect::from_min_size(pos2(r.left(), y), vec2(w, (2.0 + i as f32 * 1.6) * unit)), 0.0, mix(c.bg0, c.bg1, 0.55));
            }
            let floor = Rect::from_min_max(at(0.0, 0.66), r.max);
            rounded(p, floor, 0.0, &[(0.0, mix(c.bg1, Color32::BLACK, 0.45)), (1.0, c.bg1)]);
            let line = |a: f32| Stroke::new((1.3 * unit).max(0.6), fade(c.accent2, a));
            for i in 0..=9 {
                let t = (i as f32 / 9.0).powi(2);
                p.hline(r.x_range(), floor.top() + floor.height() * t, line(0.75 - 0.35 * t));
            }
            for i in -14..=14 {
                let x = i as f32 / 14.0;
                p.line_segment([pos2(r.center().x + x * w * 0.55, floor.top()), pos2(r.center().x + x * w * 2.2, floor.bottom())], line(0.45));
            }
        }
        Scene::Scan => {
            glow(p, at(0.5, 0.4), w * 0.6, fade(c.accent, 0.16));
            let mut y = r.top();
            while y < r.bottom() {
                p.hline(r.x_range(), y, Stroke::new(1.0, fade(c.accent, 0.07)));
                y += 4.0;
            }
        }
        Scene::Moon => {
            let moon = at(0.86, 0.3);
            glow(p, moon, h * 0.7, fade(c.accent, 0.4));
            let size = h * 0.2;
            rounded(p, Rect::from_center_size(moon, Vec2::splat(size * 2.0)), size, &[(0.0, mix(c.accent, WHITE, 0.35)), (1.0, mix(c.accent, Color32::BLACK, 0.45))]);
            for (x, y, s) in [(-0.4, -0.3, 0.2), (0.25, 0.1, 0.28), (-0.2, 0.45, 0.16), (0.45, -0.45, 0.12)] {
                p.circle_filled(moon + vec2(x, y) * size, s * size, fade(Color32::BLACK, 0.14));
            }
            silk(0.72, 0.05, 0.5, 0.05, fade(c.accent2, 0.22), fade(c.accent, 0.12));
            silk(0.9, 0.06, 1.9, 0.09, fade(Color32::BLACK, 0.5), fade(c.accent, 0.25));
        }
        Scene::Embers => {
            glow(p, at(0.5, 1.1), h * 0.95, fade(c.accent, 0.6));
            glow(p, at(0.05, 1.0), h * 0.5, fade(c.accent2, 0.35));
            // Soft sparks, scattered the same way every time.
            for i in 0..46u32 {
                let n = |k: u32| ((i * k) % 101) as f32 / 101.0;
                let (x, y) = (n(37), 0.05 + 0.95 * n(59));
                let size = (3.0 + 13.0 * n(23) * y) * unit;
                glow(p, at(x, y), size * 2.0, fade(mix(c.accent, c.accent2, n(71)), 0.25 + 0.6 * y));
            }
        }
        Scene::Petals => {
            glow(p, at(0.85, 0.0), h * 0.8, fade(WHITE, 0.9));
            silk(0.7, 0.08, 0.6, 0.08, fade(WHITE, 0.5), fade(c.accent, 0.12));
            for i in 0..30u32 {
                let n = |k: u32| ((i * k + 7) % 97) as f32 / 97.0;
                let (center, angle, size) = (at(n(41), n(67)), n(29) * TAU, (7.0 + 9.0 * n(13)) * unit);
                let (along, across) = (Vec2::angled(angle), Vec2::angled(angle + PI / 2.0));
                let outline = (0..18)
                    .map(|k| {
                        let a = k as f32 / 18.0 * TAU;
                        center + along * a.cos() * size + across * a.sin() * size * (0.5 - 0.16 * a.cos())
                    })
                    .collect();
                let tint = mix(c.accent, WHITE, 0.45 + n(83) * 0.4);
                p.add(Shape::convex_polygon(outline, fade(tint, 0.85), Stroke::new(1.0, fade(WHITE, 0.6))));
            }
        }
        Scene::Water => {
            glow(p, at(0.35, -0.1), h * 0.9, fade(mix(c.accent, WHITE, 0.4), 0.55));
            // Light falling through the surface.
            for (x, spread, a) in [(0.12, 0.1, 0.16), (0.3, 0.14, 0.12), (0.52, 0.09, 0.14), (0.72, 0.16, 0.09)] {
                let light = fade(WHITE, a);
                band(p, |t| (at(x + t * 0.16, t * 0.95), at(x + 0.05 + t * (0.16 + spread), t * 0.95)), |t| {
                    (fade(light, 1.0 - t), fade(light, 1.0 - t))
                });
            }
            silk(0.78, 0.05, 0.2, 0.09, fade(c.accent, 0.3), fade(c.accent2, 0.35));
            silk(0.9, 0.05, 2.0, 0.08, fade(c.accent2, 0.35), fade(c.accent, 0.2));
            bubbles(&[(0.09, 0.78, 34.0), (0.12, 0.62, 18.0), (0.1, 0.5, 9.0), (0.13, 0.38, 13.0), (0.94, 0.68, 42.0), (0.91, 0.52, 20.0), (0.96, 0.4, 12.0), (0.93, 0.28, 8.0), (0.55, 0.9, 30.0), (0.6, 0.78, 12.0), (0.78, 0.92, 18.0), (0.33, 0.94, 22.0)], 0.9);
        }
        Scene::Aurora => {
            glow(p, at(0.85, 0.95), h * 0.8, fade(c.accent, 0.35));
            glow(p, at(0.05, 0.1), h * 0.6, fade(c.accent2, 0.28));
            silk(0.32, 0.16, 0.2, 0.1, fade(c.accent2, 0.4), fade(c.accent, 0.16));
            silk(0.55, 0.2, 1.5, 0.12, fade(c.accent, 0.2), fade(c.accent2, 0.36));
            silk(0.85, 0.09, 2.6, 0.07, fade(c.accent, 0.42), fade(c.accent2, 0.18));
            for (y, phase) in [(0.36, 0.25), (0.6, 1.55), (0.88, 2.65)] {
                silk(y, 0.15, phase, 0.002, fade(WHITE, 0.35), fade(WHITE, 0.08));
            }
        }
        Scene::Swoosh => {
            let [lime, orange] = [Color32::from_rgb(0x9f, 0xd3, 0x1f), Color32::from_rgb(0xff, 0x96, 0x1f)];
            let strength = if c.dark { 0.4 } else { 0.9 };
            let sweep = |from: f32, to: f32, bend: f32, thick: f32, color: Color32| {
                band(
                    p,
                    |t| {
                        let y = from + (to - from) * t + bend * (t * PI).sin();
                        let half = thick * (0.15 + t);
                        (at(t, y - half), at(t, y + half))
                    },
                    |_| (fade(mix(color, WHITE, 0.25), strength), fade(color, strength)),
                );
            };
            sweep(1.02, 0.62, -0.02, 0.09, c.accent2);
            sweep(1.06, 0.76, 0.02, 0.07, lime);
            sweep(1.08, 0.88, 0.05, 0.06, orange);
            sweep(1.1, 1.0, 0.06, 0.06, c.accent);
            let rings = |center: Pos2, size: f32, color: Color32| {
                for i in 1..=4 {
                    let line = Stroke::new(if i % 2 == 0 { 7.0 } else { 2.5 } * unit, fade(color, strength * 0.65));
                    p.circle_stroke(center, size * i as f32 / 4.0, line);
                }
                p.circle_filled(center, size * 0.12, fade(color, strength));
            };
            rings(at(0.93, 0.16), h * 0.17, c.accent2);
            rings(at(0.1, 0.5), h * 0.09, orange);
            rings(at(0.965, 0.5), h * 0.07, c.accent);
            // Halftone fading away from the corner.
            for y in 0..16 {
                for x in 0..22 {
                    let size = 3.6 * unit * (1.0 - (x as f32 / 22.0).hypot(y as f32 / 16.0));
                    if size > 0.4 * unit {
                        let shift = if y % 2 == 0 { 0.0 } else { 6.0 };
                        let pos = r.min + vec2(x as f32 * 12.0 + shift + 6.0, y as f32 * 11.0 + 6.0) * unit;
                        p.circle_filled(pos, size, fade(c.accent, strength * 0.45));
                    }
                }
            }
        }
    }
}

/// How far a panel hides what is behind it.
pub const GLASS: f32 = 0.86;
/// The shine on the top edge of a dark panel. Light panels are nearly white already.
pub const SHINE: f32 = 0.1;

/// A pane of glass with a lit upper band of the given height.
pub fn glass(p: &Painter, c: &Palette, r: Rect, radius: f32, lit: f32) {
    p.extend(glass_shapes(p.pixels_per_point(), c, r, radius, lit));
}

pub fn glass_shapes(scale: f32, c: &Palette, r: Rect, radius: f32, lit: f32) -> Vec<Shape> {
    let depth = Color32::from_black_alpha(if c.dark { 95 } else { 50 });
    let shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: depth };
    let body = |k: Color32| fade(k, GLASS);
    let fill = [(0.0, body(c.panel)), (0.6, body(c.panel)), (1.0, body(mix(c.panel, c.accent, 0.08)))];
    let mut out = vec![shadow.as_shape(r, radius).into(), rounded_shape(scale, r, radius, &fill)];
    if lit > 0.0 && c.look.gloss > 0.0 {
        let g = c.look.gloss;
        let (a, b) = if c.dark { (SHINE * g, 0.03 * g) } else { (0.9 * g, 0.35 * g) };
        let end = (lit / r.height()).min(1.0);
        let cut = (end + 0.5 / r.height()).min(1.0);
        out.push(rounded_shape(scale, r, radius, &[(0.0, fade(WHITE, a)), (end, fade(WHITE, b)), (cut, CLEAR), (1.0, CLEAR)]));
    }
    let edge = Stroke::new(1.0, mix(c.border, c.accent, 0.35));
    out.push(Shape::Rect(egui::epaint::RectShape::stroke(r, radius, edge, StrokeKind::Inside)));
    let inner = Stroke::new(1.0, fade(WHITE, if c.dark { 0.13 } else { 0.85 } * c.look.gloss.max(0.3)));
    out.push(Shape::Rect(egui::epaint::RectShape::stroke(r.shrink(1.0), (radius - 1.0).max(0.0), inner, StrokeKind::Inside)));
    out
}

/// Gradient of a gel surface. The part behind the label never gets closer to the ink than the color itself.
pub fn gel_stops(color: Color32, ink: Color32, gloss: f32) -> [(f32, Color32); 4] {
    let (up, down) = (|t| mix(color, WHITE, t * gloss), |t| mix(color, Color32::BLACK, t * gloss));
    if ink == WHITE {
        [(0.0, up(0.3)), (0.48, color), (0.5, down(0.14)), (1.0, up(0.1))]
    } else {
        [(0.0, up(0.6)), (0.48, up(0.2)), (0.5, color), (1.0, up(0.35))]
    }
}

/// A glossy button face. `lift` brightens it on hover, `press` darkens it.
pub fn gel(p: &Painter, c: &Palette, r: Rect, radius: f32, color: Color32, lift: f32, press: f32, alpha: f32) {
    let ink = readable_on(color);
    let base = mix(color, Color32::BLACK, 0.14 * press);
    if lift > 0.0 {
        let halo = Shadow { offset: [0, 0], blur: 14, spread: 1, color: fade(color, 0.55 * lift * alpha) };
        p.add(halo.as_shape(r, radius));
    }
    let stops = gel_stops(base, ink, c.look.gloss).map(|(t, k)| (t, fade(k, alpha)));
    rounded(p, r, radius, &stops);
    p.rect_stroke(r, radius, Stroke::new(1.0, fade(mix(color, Color32::BLACK, 0.35), alpha)), StrokeKind::Inside);
    p.rect_stroke(r.shrink(1.0), (radius - 1.0).max(0.0), Stroke::new(1.0, fade(WHITE, 0.4 * alpha * c.look.gloss)), StrokeKind::Inside);
}

/// A quiet button face: brushed glass instead of color.
pub fn soft_shapes(scale: f32, c: &Palette, r: Rect, radius: f32, lift: f32, press: f32, alpha: f32) -> Vec<Shape> {
    let k = mix(c.raised, c.hover, lift.max(press));
    let g = c.look.gloss;
    let top = mix(k, WHITE, if c.dark { 0.1 } else { 0.85 } * g);
    let low = if c.dark { mix(k, Color32::BLACK, 0.12 * g) } else { mix(k, c.accent, 0.05 * g) };
    let stops = [(0.0, top), (0.48, mix(top, k, 0.7)), (0.5, low), (1.0, k)].map(|(t, k)| (t, fade(k, alpha)));
    let edge = mix(c.border, c.accent, 0.2 + 0.6 * lift);
    vec![
        rounded_shape(scale, r, radius, &stops),
        Shape::Rect(egui::epaint::RectShape::stroke(r, radius, Stroke::new(1.0, fade(edge, alpha)), StrokeKind::Inside)),
        Shape::Rect(egui::epaint::RectShape::stroke(r.shrink(1.0), (radius - 1.0).max(0.0), Stroke::new(1.0, fade(WHITE, if c.dark { 0.08 } else { 0.7 } * alpha)), StrokeKind::Inside)),
    ]
}

/// A glass ball.
pub fn orb(p: &Painter, center: Pos2, r: f32, color: Color32, alpha: f32) {
    let box_ = Rect::from_center_size(center, Vec2::splat(r * 2.0));
    let shadow = Shadow { offset: [0, 1], blur: 5, spread: 0, color: Color32::from_black_alpha((90.0 * alpha) as u8) };
    p.add(shadow.as_shape(box_, r));
    let stops = [(0.0, mix(color, WHITE, 0.15)), (0.55, mix(color, Color32::BLACK, 0.12)), (1.0, mix(color, WHITE, 0.55))];
    rounded(p, box_, r, &stops.map(|(t, k)| (t, fade(k, alpha))));
    p.circle_stroke(center, r - 0.5, Stroke::new(1.0, fade(mix(color, Color32::BLACK, 0.45), 0.8 * alpha)));
    let shine = Rect::from_center_size(center - vec2(0.0, r * 0.42), vec2(r * 1.35, r * 0.85));
    rounded(p, shine, r, &[(0.0, fade(WHITE, 0.85 * alpha)), (1.0, fade(WHITE, 0.08 * alpha))]);
}

/// A recessed track.
pub fn groove(p: &Painter, c: &Palette, r: Rect, radius: f32, alpha: f32) {
    let base = c.well();
    rounded(p, r, radius, &[(0.0, fade(mix(base, Color32::BLACK, if c.dark { 0.4 } else { 0.14 }), alpha)), (0.45, fade(base, alpha)), (1.0, fade(base, alpha))]);
    p.rect_stroke(r, radius, Stroke::new(1.0, fade(c.border, alpha)), StrokeKind::Inside);
}

/// The highlight behind a selected or hovered list row.
pub fn row_light(p: &Painter, c: &Palette, r: Rect, hover: f32, on: f32) {
    let a = (hover * 0.45 + on).min(1.0);
    if a <= 0.0 {
        return;
    }
    let k = c.look.corner.min(7.0);
    rounded(p, r, k, &[(0.0, fade(c.accent, 0.12 * a)), (0.5, fade(c.accent, 0.2 * a)), (1.0, fade(c.accent, 0.34 * a))]);
    p.rect_stroke(r, k, Stroke::new(1.0, fade(c.accent, 0.65 * a)), StrokeKind::Inside);
    p.rect_stroke(r.shrink(1.0), (k - 1.0).max(0.0), Stroke::new(1.0, fade(WHITE, if c.dark { 0.12 } else { 0.6 } * a)), StrokeKind::Inside);
}
