//! Panels, buttons, rows and switches, built the way each theme's world built them.

use super::{
    aero::{self, rounded, rounded_shape},
    art::{self, Hue, Icon},
    theme::{Palette, Skin, fade, hex, mix, readable_on},
};
use egui::{
    Color32, Context, FontId, Id, Mesh, Painter, Pos2, Rect, Shadow, Shape, Stroke, StrokeKind, Vec2, epaint::RectShape, pos2,
    vec2,
};

const WHITE: Color32 = Color32::WHITE;
const BLACK: Color32 = Color32::BLACK;

/// Remembers the colors in use, for controls that are not handed any.
pub fn begin(ctx: &Context, c: &Palette) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("palette"), *c));
}

pub fn current(ctx: &Context) -> Palette {
    ctx.data(|d| d.get_temp(Id::unique("palette"))).unwrap_or_else(|| super::theme::find("", None))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pane {
    /// A panel with a title in its upper 37 points.
    Titled,
    /// A panel without title.
    Box,
    /// The bar across the top.
    Bar,
    /// The navigation at the side.
    Rail,
    /// The frame around the picture.
    Stage,
    /// Something small that floats: a notice, a label.
    Float,
}

/// Height of the title area of a panel.
pub const TITLE: f32 = 37.0;

fn stroke(r: Rect, radius: f32, width: f32, color: Color32) -> Shape {
    RectShape::stroke(r, radius.max(0.0), Stroke::new(width, color), StrokeKind::Inside).into()
}

fn drop_shadow(r: Rect, radius: f32, down: i8, blur: u8, color: Color32) -> Shape {
    Shadow { offset: [0, down], blur, spread: 0, color }.as_shape(r, radius).into()
}

/// A shadow around a rectangle but not under it, for things one can see through.
fn hollow_shadow(r: Rect, radius: f32, down: f32, reach: f32, color: Color32) -> Shape {
    const CORNER: usize = 8;
    const RINGS: usize = 4;
    let mut m = Mesh::default();
    let core = r.shrink(radius);
    let corners = [core.right_bottom(), core.left_bottom(), core.left_top(), core.right_top()];
    let n = 4 * (CORNER + 1);
    for ring in 0..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let ink = fade(color, (1.0 - t) * (1.0 - t));
        for (i, corner) in corners.into_iter().enumerate() {
            for k in 0..=CORNER {
                let way = Vec2::angled((i as f32 + k as f32 / CORNER as f32) * std::f32::consts::FRAC_PI_2);
                m.colored_vertex(corner + way * (radius - 0.7 + (reach + 0.7) * t) + vec2(0.0, down * t), ink);
            }
        }
        if ring > 0 {
            for i in 0..n {
                let (a, b) = (((ring - 1) * n + i) as u32, ((ring - 1) * n + (i + 1) % n) as u32);
                m.add_triangle(a, b, a + n as u32);
                m.add_triangle(b, a + n as u32, b + n as u32);
            }
        }
    }
    Shape::mesh(m)
}

/// A slanted streak of light that stays inside `r`.
fn streak(r: Rect, x: f32, width: f32, a: f32) -> Shape {
    let lean = r.height() * 0.45;
    let mut m = Mesh::default();
    const N: usize = 10;
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let y = r.top() + r.height() * t;
        let left = r.left() + x + lean * (1.0 - t);
        let color = fade(WHITE, a * (1.0 - 0.75 * t));
        for px in [left, left + width] {
            m.colored_vertex(pos2(px.clamp(r.left(), r.right()), y), color);
        }
        if i < N {
            let k = i as u32 * 2;
            m.add_triangle(k, k + 1, k + 2);
            m.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    Shape::mesh(m)
}

/// Aero window glass: the desktop shows through, washed out and with slanted reflections.
fn window_glass(scale: f32, r: Rect, radius: f32) -> Vec<Shape> {
    let glass = hex(0xc4dcf2);
    let mut out = vec![
        hollow_shadow(r, radius, 4.0, 15.0, Color32::from_black_alpha(120)),
        rounded_shape(scale, r, radius, &[(0.0, fade(mix(glass, WHITE, 0.45), 0.8)), (0.5, fade(glass, 0.7)), (1.0, fade(mix(glass, WHITE, 0.2), 0.74))]),
    ];
    let inner = r.shrink(2.0);
    let room = Rect::from_min_max(pos2(inner.left() + radius * 0.4, inner.top()), pos2(inner.right() - radius * 0.4, inner.bottom()));
    for (x, w, a) in [(0.08, 0.14, 0.16), (0.66, 0.2, 0.14)] {
        out.push(streak(room, x * r.width(), w * r.width().min(520.0), a));
    }
    out.push(stroke(r, radius, 1.0, fade(hex(0x14304c), 0.75)));
    out.push(stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.78)));
    out
}

pub fn pane(p: &Painter, c: &Palette, r: Rect, kind: Pane) {
    p.extend(pane_shapes(p.pixels_per_point(), c, r, kind));
}

pub fn pane_shapes(scale: f32, c: &Palette, r: Rect, kind: Pane) -> Vec<Shape> {
    let radius = c.look.corner.min(r.height() / 2.0);
    let titled = kind == Pane::Titled;
    match c.look.skin {
        Skin::Seven => {
            if matches!(kind, Pane::Bar | Pane::Rail) {
                return window_glass(scale, r, radius);
            }
            if kind == Pane::Float {
                // A balloon from the notification area.
                return vec![
                    drop_shadow(r, 5.0, 3, 10, Color32::from_black_alpha(100)),
                    rounded_shape(scale, r, 5.0, &[(0.0, WHITE), (1.0, hex(0xe4eaf6))]),
                    stroke(r, 5.0, 1.0, hex(0x767f8c)),
                ];
            }
            let mut out = window_glass(scale, r, radius);
            // The page inside the window frame.
            let edge = if kind == Pane::Stage { 7.0 } else { 6.0 };
            let top = if titled { TITLE - 4.0 } else { edge };
            let page = Rect::from_min_max(r.min + vec2(edge, top), r.max - Vec2::splat(edge));
            // On whole pixels, so its edges stay sharp on every screen.
            let snap = |p: Pos2| ((p.to_vec2() * scale).round() / scale).to_pos2();
            let page = Rect::from_min_max(snap(page.min), snap(page.max));
            out.push(Shape::rect_filled(page.expand(1.0), 0.0, fade(hex(0x2a4a68), 0.7)));
            out.push(Shape::rect_filled(page, 0.0, c.panel));
            out
        }
        Skin::Dash => {
            if matches!(kind, Pane::Bar | Pane::Rail) {
                // The dashboard has no bars. Words and tiles stand in the open.
                return Vec::new();
            }
            let mut out = Vec::new();
            if kind != Pane::Float {
                // The mirror floor in front of the tile.
                let floor = Rect::from_min_size(pos2(r.left(), r.bottom() + 1.0), vec2(r.width(), 11.0));
                out.push(rounded_shape(scale, floor, 3.0, &[(0.0, fade(WHITE, 0.62)), (1.0, Color32::TRANSPARENT)]));
            }
            out.push(drop_shadow(r, radius, 2, 16, Color32::from_black_alpha(58)));
            let low = mix(c.panel, hex(0xc9d1c6), 0.75);
            let stops = [(0.0, WHITE), (0.55, mix(c.panel, low, 0.22)), (1.0, low)].map(|(t, k)| (t, fade(k, 0.96)));
            out.push(rounded_shape(scale, r, radius, &stops));
            if titled {
                let band = Rect::from_min_size(r.min, vec2(r.width(), TITLE + 1.0));
                let line = Rect::from_min_size(pos2(r.left() + 12.0, band.bottom() - 1.5), vec2(r.width() - 24.0, 1.5));
                out.push(rounded_shape(scale, line, 0.7, &[(0.0, fade(c.accent2, 0.75)), (1.0, fade(c.accent2, 0.75))]));
            }
            out.push(stroke(r, radius, 1.0, fade(hex(0x8f9a8b), 0.5)));
            out.push(stroke(r.shrink(1.0), radius - 1.0, 1.0, WHITE));
            out
        }
        Skin::Flat => {
            let solid = fade(c.panel, if kind == Pane::Float || c.look.solid { 1.0 } else { 0.95 });
            let mut out = vec![
                drop_shadow(r, radius, 2, 10, Color32::from_black_alpha(if c.dark { 70 } else { 34 })),
                rounded_shape(scale, r, radius, &[(0.0, solid), (1.0, solid)]),
                stroke(r, radius, 1.0, if c.dark { fade(c.border, 0.85) } else { fade(c.border, 0.7) }),
            ];
            if titled && c.look.gloss > 0.0 {
                // The one spot of color, like the edge of a poster.
                let bar = Rect::from_min_size(r.min + vec2(radius, 0.0), vec2(r.width() - 2.0 * radius, 2.0));
                out.push(rounded_shape(scale, bar, 1.0, &[(0.0, c.accent), (1.0, c.accent)]));
            }
            out
        }
        Skin::Neon => {
            let light = if kind == Pane::Stage { c.accent2 } else { c.accent };
            let see = if c.look.solid { 1.0 } else { 0.9 };
            let body = [(0.0, fade(mix(c.panel, light, 0.05), see)), (0.4, fade(c.panel, see)), (1.0, fade(mix(c.panel, BLACK, 0.15), see))];
            vec![
                drop_shadow(r, radius, 0, 16, fade(light, 0.13)),
                rounded_shape(scale, r, radius, &body),
                stroke(r, radius, 1.0, mix(c.border, light, 0.6)),
            ]
        }
        Skin::Crt => {
            let line = fade(c.accent, 0.5);
            let mut out = vec![rounded_shape(scale, r, 0.0, &[(0.0, fade(c.panel, 0.93)), (1.0, fade(c.panel, 0.93))]), stroke(r, 0.0, 1.0, line)];
            if titled {
                out.push(Shape::hline(r.x_range(), r.top() + TITLE - 1.5, Stroke::new(1.0, line)));
            }
            for (corner, x, y) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.right_bottom(), -1.0, -1.0), (r.left_bottom(), 1.0, -1.0)] {
                for d in [vec2(9.0 * x, 2.0 * y), vec2(2.0 * x, 9.0 * y)] {
                    out.push(Shape::rect_filled(Rect::from_two_pos(corner, corner + d), 0.0, c.accent));
                }
            }
            out
        }
        Skin::Metal => {
            let mut out = vec![
                drop_shadow(r, radius, 4, 16, Color32::from_black_alpha(150)),
                rounded_shape(scale, r, radius, &[(0.0, mix(c.panel, WHITE, 0.1)), (0.12, mix(c.panel, WHITE, 0.03)), (1.0, mix(c.panel, BLACK, 0.3))].map(|(t, k)| (t, fade(k, 0.96)))),
                stroke(r, radius, 1.0, mix(c.panel, c.accent, 0.42)),
                stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.05)),
            ];
            if titled {
                let y = r.top() + TITLE - 1.0;
                out.push(Shape::hline(r.left() + 12.0..=r.right() - 12.0, y, Stroke::new(1.0, fade(c.accent, 0.4))));
            }
            out
        }
        Skin::Paper => {
            let mut out = vec![
                drop_shadow(r, radius, 1, 5, Color32::from_black_alpha(38)),
                rounded_shape(scale, r, radius, &[(0.0, c.panel), (1.0, c.panel)]),
                stroke(r, radius, 1.0, fade(c.border, 0.75)),
            ];
            if titled {
                let y = r.top() + TITLE - 1.0;
                out.push(Shape::hline(r.left() + 14.0..=r.right() - 14.0, y, Stroke::new(1.0, fade(c.border, 0.9))));
            }
            out
        }
        Skin::Pro => {
            let mut out = vec![
                drop_shadow(r, radius, 1, 6, Color32::from_black_alpha(if c.dark { 70 } else { 24 })),
                rounded_shape(scale, r, radius, &[(0.0, c.panel), (1.0, c.panel)]),
            ];
            if titled {
                let end = ((TITLE - 1.0) / r.height()).min(1.0);
                let none = Color32::TRANSPARENT;
                out.push(rounded_shape(scale, r, radius, &[(0.0, c.header()), (end, c.header()), ((end + 0.001).min(1.0), none), (1.0, none)]));
                out.push(Shape::hline(r.x_range(), r.top() + TITLE - 1.0, Stroke::new(1.0, c.border)));
            }
            out.push(stroke(r, radius, 1.0, c.border));
            out
        }
        Skin::Glass => {
            let lit = match kind {
                Pane::Titled => TITLE,
                Pane::Bar => 19.0,
                Pane::Stage => 9.0,
                Pane::Float => r.height() * 0.5,
                _ => 0.0,
            };
            aero::glass_shapes(scale, c, r, c.look.corner, lit)
        }
    }
}

/// A title the way the theme writes them.
pub fn title(c: &Palette, text: &str) -> String {
    match c.look.skin {
        Skin::Dash => text.to_lowercase(),
        Skin::Flat if c.look.gloss > 0.0 && !c.dark => text.to_lowercase(),
        Skin::Crt => text.to_uppercase(),
        _ => text.to_string(),
    }
}

pub fn title_font(c: &Palette, size: f32) -> FontId {
    use super::widgets::{bold, regular};
    match c.look.skin {
        Skin::Dash => regular(size + 4.0),
        Skin::Flat if c.look.gloss > 0.0 && !c.dark => regular(size + 3.0),
        Skin::Seven => regular(size),
        Skin::Crt => bold(size - 1.5),
        _ => bold(size),
    }
}

pub fn title_ink(c: &Palette) -> Color32 {
    match c.look.skin {
        Skin::Neon | Skin::Metal | Skin::Crt => c.accent_text(),
        _ => c.text,
    }
}

/// Writes the title of a panel.
pub fn heading(p: &Painter, c: &Palette, left: Pos2, text: &str, size: f32) {
    let g = p.layout_no_wrap(title(c, text), title_font(c, size), title_ink(c));
    let at = pos2(left.x, left.y - g.size().y / 2.0);
    if c.look.skin == Skin::Seven {
        // The white mist that keeps window titles readable on any desktop.
        let mist = Shadow { offset: [0, 0], blur: 18, spread: 2, color: fade(WHITE, 0.7) };
        p.add(mist.as_shape(Rect::from_min_size(at, g.size()).shrink2(vec2(4.0, 6.0)), 6.0));
    }
    p.galley(at, g, title_ink(c));
}

fn four(a: u32, b: u32, d: u32, e: u32) -> [(f32, Color32); 4] {
    [(0.0, hex(a)), (0.49, hex(b)), (0.5, hex(d)), (1.0, hex(e))]
}

/// A color from the original systems, or its counterpart when another accent was picked.
fn tone(c: &Palette, k: u32) -> Color32 {
    let k = hex(k);
    if c.accent == hex(0x1c68b8) || c.accent == hex(0x457f06) {
        return k;
    }
    let depth = 1.0 - k.r().min(k.g()).min(k.b()) as f32 / 255.0;
    mix(WHITE, c.accent, depth * 0.72)
}

fn tones(c: &Palette, a: u32, b: u32, d: u32, e: u32) -> [(f32, Color32); 4] {
    [(0.0, tone(c, a)), (0.49, tone(c, b)), (0.5, tone(c, d)), (1.0, tone(c, e))]
}

/// The face of a button in the themes that copy real systems.
fn system_face(c: &Palette, lift: f32, press: f32) -> [(f32, Color32); 4] {
    let (rest, over, down) = if c.look.skin == Skin::Seven {
        (four(0xf5f5f5, 0xebebeb, 0xdddddd, 0xcfcfcf), tones(c, 0xeaf6fd, 0xd9f0fc, 0xbee6fd, 0xa7d9f5), tones(c, 0xe5f4fc, 0xc4e5f6, 0x98d1ef, 0x68b3db))
    } else {
        (four(0xffffff, 0xf0f3ee, 0xe1e6de, 0xd0d7cc), tones(c, 0xffffff, 0xf4fbe6, 0xdcf0b4, 0xc2e47e), tones(c, 0xd6eea6, 0xc4e484, 0xb6db68, 0xaed65a))
    };
    between(between(rest, over, lift), down, press)
}

/// The green bar behind the chosen line of the dashboard.
fn dash_bar(c: &Palette) -> [(f32, Color32); 4] {
    if c.accent == hex(0x457f06) {
        return four(0x4d8a09, 0x447c07, 0x3b6e04, 0x468006);
    }
    aero::gel_stops(c.accent, c.on_accent, 0.5)
}

fn between(a: [(f32, Color32); 4], b: [(f32, Color32); 4], t: f32) -> [(f32, Color32); 4] {
    [0, 1, 2, 3].map(|i| (a[i].0, mix(a[i].1, b[i].1, t)))
}

/// The face of a quiet button.
pub fn button(p: &Painter, c: &Palette, r: Rect, radius: f32, lift: f32, press: f32, alpha: f32) {
    p.extend(button_shapes(p.pixels_per_point(), c, r, radius, lift, press, alpha));
}

pub fn button_shapes(scale: f32, c: &Palette, r: Rect, radius: f32, lift: f32, press: f32, alpha: f32) -> Vec<Shape> {
    let flat = |k: Color32| [(0.0, fade(k, alpha)), (1.0, fade(k, alpha))];
    let k = mix(c.raised, c.hover, lift.max(press));
    match c.look.skin {
        Skin::Seven => {
            let radius = radius.min(3.0);
            let face = system_face(c, lift, press);
            let edge = mix(mix(hex(0x707070), tone(c, 0x3c7fb1), lift), tone(c, 0x2c628b), press);
            vec![
                rounded_shape(scale, r, radius, &face.map(|(t, k)| (t, fade(k, alpha)))),
                stroke(r, radius, 1.0, fade(edge, alpha)),
                stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.85 * alpha * (1.0 - press))),
            ]
        }
        Skin::Dash => {
            let face = system_face(c, lift, press);
            vec![
                drop_shadow(r, radius, 1, 4, Color32::from_black_alpha((44.0 * alpha) as u8)),
                rounded_shape(scale, r, radius, &face.map(|(t, k)| (t, fade(k, alpha)))),
                stroke(r, radius, 1.0, fade(mix(hex(0x9da79a), tone(c, 0x6ea51c), lift), alpha)),
                stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.9 * alpha)),
            ]
        }
        Skin::Flat => vec![rounded_shape(scale, r, radius, &flat(mix(k, c.accent, 0.12 * press)))],
        Skin::Pro => vec![
            rounded_shape(scale, r, radius, &flat(mix(k, c.accent, 0.12 * press))),
            stroke(r, radius, 1.0, fade(mix(c.border, c.text, 0.06 + 0.14 * lift), alpha)),
        ],
        Skin::Paper => vec![
            rounded_shape(scale, r, radius, &flat(mix(c.panel, k, lift.max(press)))),
            stroke(r, radius, 1.0, fade(mix(c.border, c.accent, lift * 0.7), alpha)),
        ],
        Skin::Neon => {
            let line = mix(mix(c.border, c.accent2, 0.55), c.accent2, lift);
            let mut out = Vec::new();
            if lift > 0.0 {
                out.push(drop_shadow(r, radius, 0, 14, fade(c.accent2, 0.4 * lift * alpha)));
            }
            out.push(rounded_shape(scale, r, radius, &flat(mix(mix(c.panel, BLACK, 0.2), c.accent2, 0.1 * lift + 0.12 * press))));
            out.push(stroke(r, radius, 1.2, fade(line, alpha)));
            out
        }
        Skin::Crt => vec![
            rounded_shape(scale, r, 0.0, &flat(mix(c.panel, c.accent, 0.16 * lift + 0.2 * press))),
            stroke(r, 0.0, 1.0, fade(c.accent, (0.5 + 0.5 * lift) * alpha)),
        ],
        Skin::Metal => {
            let k = mix(k, BLACK, 0.25 * press);
            vec![
                rounded_shape(scale, r, radius, &[(0.0, fade(mix(k, WHITE, 0.1), alpha)), (1.0, fade(mix(k, BLACK, 0.35), alpha))]),
                stroke(r, radius, 1.0, fade(mix(mix(c.accent, BLACK, 0.5), c.accent2, lift), alpha)),
                stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.06 * alpha)),
            ]
        }
        Skin::Glass => aero::soft_shapes(scale, c, r, radius, lift, press, alpha),
    }
}

/// The face of a button that carries a color.
pub fn strong(p: &Painter, c: &Palette, r: Rect, radius: f32, color: Color32, lift: f32, press: f32, alpha: f32) {
    let flat = |k: Color32| [(0.0, fade(k, alpha)), (1.0, fade(k, alpha))];
    let k = mix(color, BLACK, 0.14 * press);
    match c.look.skin {
        Skin::Flat | Skin::Pro | Skin::Paper => rounded(p, r, radius, &flat(mix(k, readable_on(color), 0.1 * lift * (1.0 - press)))),
        Skin::Neon => {
            p.add(drop_shadow(r, radius, 0, 14, fade(color, (0.16 + 0.2 * lift) * alpha)));
            rounded(p, r, radius, &[(0.0, fade(mix(k, WHITE, 0.22), alpha)), (1.0, fade(k, alpha))]);
            p.add(stroke(r, radius, 1.2, fade(mix(color, WHITE, 0.55), alpha)));
        }
        Skin::Crt => {
            rounded(p, r, 0.0, &flat(mix(k, WHITE, 0.2 * lift)));
        }
        Skin::Metal => {
            p.add(drop_shadow(r, radius, 2, 6, Color32::from_black_alpha((130.0 * alpha) as u8)));
            let up = |t| fade(mix(k, WHITE, t), alpha);
            rounded(p, r, radius, &[(0.0, up(0.2 + 0.12 * lift)), (0.5, up(0.05)), (1.0, up(0.0))]);
            p.add(stroke(r, radius, 1.0, fade(mix(color, BLACK, 0.45), alpha)));
            p.add(stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.16 * alpha)));
        }
        Skin::Dash => {
            if lift > 0.0 {
                p.add(drop_shadow(r, radius, 0, 16, fade(mix(color, c.accent2, 0.7), 0.8 * lift * alpha)));
            }
            p.add(drop_shadow(r, radius, 2, 6, Color32::from_black_alpha((70.0 * alpha) as u8)));
            let stops = aero::gel_stops(k, readable_on(color), 0.9);
            rounded(p, r, radius, &stops.map(|(t, k)| (t, fade(k, alpha))));
            p.add(stroke(r, radius, 1.0, fade(mix(color, BLACK, 0.4), alpha)));
            p.add(stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(mix(c.accent2, WHITE, 0.4), 0.55 * alpha)));
        }
        Skin::Seven if quiet_primary(c, r, color) => {
            // The default button of a dialog: gray like the others, with a blue glow inside its edge.
            button(p, c, r, radius, 0.35 + 0.65 * lift, press, alpha);
            for (inset, a) in [(1.0, 0.95), (2.0, 0.5)] {
                p.add(stroke(r.shrink(inset), 2.0, 1.0, fade(tone(c, 0x45c4f4), a * alpha)));
            }
        }
        _ => aero::gel(p, c, r, radius, color, lift, press, alpha),
    }
}

fn quiet_primary(c: &Palette, r: Rect, color: Color32) -> bool {
    c.look.skin == Skin::Seven && color == c.accent && (24.0..40.0).contains(&r.height())
}

/// Behind the chosen one of several options.
pub fn chosen(p: &Painter, c: &Palette, r: Rect, radius: f32, lift: f32, alpha: f32) {
    if c.look.skin == Skin::Seven {
        // A toolbar button that stays pressed.
        let radius = radius.min(3.0);
        rounded(p, r, radius, &tones(c, 0xe2f3fd, 0xc4e6f9, 0xa3d8f5, 0xb9e6fb).map(|(t, k)| (t, fade(k, alpha))));
        p.add(stroke(r, radius, 1.0, fade(tone(c, 0x2c628b), alpha)));
        p.add(stroke(r.shrink(1.0), radius - 1.0, 1.0, fade(WHITE, 0.55 * alpha)));
    } else {
        strong(p, c, r, radius, c.accent, lift, 0.0, alpha);
    }
}

/// The ink on a chosen option, and on buttons of the usual size in the main color.
pub fn chosen_ink(c: &Palette) -> Color32 {
    if c.look.skin == Skin::Seven { c.text } else { c.on_accent }
}

/// The colors on a list row that is `on`. Some themes fill it, so text has to turn over.
pub fn on_row(c: &Palette, on: f32) -> Palette {
    let mut c = *c;
    if matches!(c.look.skin, Skin::Dash | Skin::Crt) {
        c.muted = mix(c.muted, mix(c.on_accent, c.accent, 0.06), on);
        c.text = mix(c.text, c.on_accent, on);
        if c.look.skin == Skin::Crt && on > 0.5 {
            // Dark pixels on a bright line.
            c.art[0] = c.panel;
        }
    }
    c
}

/// The highlight behind a hovered or selected list row.
pub fn row(p: &Painter, c: &Palette, r: Rect, hover: f32, on: f32) {
    let a = (hover * 0.45 + on).min(1.0);
    if a <= 0.0 {
        return;
    }
    match c.look.skin {
        Skin::Seven => {
            let quiet = [(0.0, tone(c, 0xfafbfd)), (1.0, tone(c, 0xe6f0fc))];
            let full = [(0.0, tone(c, 0xe0edfb)), (1.0, tone(c, 0xc0daf8))];
            let show = hover.max(on);
            rounded(p, r, 3.0, &[0, 1].map(|i| (quiet[i].0, fade(mix(quiet[i].1, full[i].1, on), show))));
            p.add(stroke(r, 3.0, 1.0, fade(mix(tone(c, 0xb8d6fb), tone(c, 0x7da2ce), on), show)));
            p.add(stroke(r.shrink(1.0), 2.0, 1.0, fade(WHITE, 0.6 * show)));
        }
        Skin::Dash => {
            if hover > 0.0 && on < 1.0 {
                rounded(p, r, 5.0, &[(0.0, fade(c.accent2, 0.14 * hover)), (1.0, fade(c.accent2, 0.34 * hover))]);
            }
            if on > 0.0 {
                p.add(drop_shadow(r, 5.0, 0, 10, fade(c.accent2, 0.75 * on)));
                rounded(p, r, 5.0, &dash_bar(c).map(|(t, k)| (t, fade(k, on))));
                p.add(stroke(r, 5.0, 1.0, fade(mix(c.accent, BLACK, 0.3), on)));
                p.add(stroke(r.shrink(1.0), 4.0, 1.0, fade(mix(c.accent2, WHITE, 0.4), 0.6 * on)));
            }
        }
        Skin::Crt => rounded(p, r, 0.0, &[(0.0, fade(c.accent, a.max(on))), (1.0, fade(c.accent, a.max(on)))].map(|(t, k)| (t, if on > 0.0 { k } else { fade(c.accent, 0.18 * hover) }))),
        Skin::Flat | Skin::Pro | Skin::Paper => {
            let radius = c.look.button.min(8.0);
            let k = fade(c.accent, 0.07 * hover + 0.15 * on);
            rounded(p, r, radius, &[(0.0, k), (1.0, k)]);
            let mark = Rect::from_center_size(pos2(r.left() + 2.0, r.center().y), vec2(3.0, (r.height() - 14.0).max(8.0) * on));
            if on > 0.0 {
                rounded(p, mark, 1.5, &[(0.0, fade(c.accent, on)), (1.0, fade(c.accent, on))]);
            }
        }
        Skin::Neon => {
            let radius = c.look.button.min(8.0);
            rounded(p, r, radius, &[(0.0, fade(c.accent, 0.06 * a)), (1.0, fade(c.accent, 0.24 * a))]);
            if on > 0.0 {
                p.add(drop_shadow(r, radius, 0, 10, fade(c.accent, 0.14 * on)));
            }
            p.add(stroke(r, radius, 1.2, fade(mix(c.accent, WHITE, 0.25), a)));
        }
        Skin::Metal => {
            rounded(p, r, 4.0, &[(0.0, fade(c.accent, 0.24 * a)), (1.0, fade(c.accent, 0.08 * a))]);
            p.add(stroke(r, 4.0, 1.0, fade(c.accent, 0.7 * a)));
        }
        Skin::Glass => aero::row_light(p, c, r, hover, on),
    }
}

/// The recessed part of a control.
pub fn groove(p: &Painter, c: &Palette, r: Rect, radius: f32, alpha: f32) {
    let base = c.well();
    let flat = |k: Color32| [(0.0, fade(k, alpha)), (1.0, fade(k, alpha))];
    match c.look.skin {
        Skin::Seven => {
            rounded(p, r, radius.min(2.0), &flat(hex(0xe7eaea)));
            p.add(stroke(r, radius.min(2.0), 1.0, fade(hex(0xa9b0b5), alpha)));
        }
        Skin::Dash => {
            rounded(p, r, radius, &[(0.0, fade(hex(0xb4bdb0), alpha)), (0.4, fade(hex(0xd5dbd1), alpha)), (1.0, fade(hex(0xe6eae3), alpha))]);
            p.add(stroke(r, radius, 1.0, fade(hex(0x98a394), alpha)));
        }
        Skin::Flat | Skin::Pro => rounded(p, r, radius, &flat(base)),
        Skin::Paper => {
            rounded(p, r, radius, &flat(mix(c.panel, c.text, 0.05)));
            p.add(stroke(r, radius, 1.0, fade(c.border, alpha)));
        }
        Skin::Crt => {
            rounded(p, r, 0.0, &flat(base));
            p.add(stroke(r, 0.0, 1.0, fade(c.accent, 0.45 * alpha)));
        }
        Skin::Neon => {
            rounded(p, r, radius, &flat(mix(c.panel, BLACK, 0.5)));
            p.add(stroke(r, radius, 1.0, fade(mix(c.border, c.accent2, 0.4), alpha)));
        }
        _ => aero::groove(p, c, r, radius, alpha),
    }
}

/// The filled part of a track.
pub fn filled(p: &Painter, c: &Palette, r: Rect, radius: f32, alpha: f32) {
    match c.look.skin {
        Skin::Seven => {
            rounded(p, r, 1.5, &[(0.0, fade(tone(c, 0x9fd6f7), alpha)), (1.0, fade(tone(c, 0x3c8fd0), alpha))]);
            p.add(stroke(r, 1.5, 1.0, fade(tone(c, 0x2c628b), alpha)));
        }
        Skin::Dash => {
            rounded(p, r, radius, &[(0.0, fade(tone(c, 0xc8ee72), alpha)), (0.5, fade(tone(c, 0x8cc81e), alpha)), (1.0, fade(tone(c, 0x6aa80c), alpha))]);
            p.add(stroke(r, radius, 1.0, fade(mix(c.accent, BLACK, 0.05), alpha)));
        }
        Skin::Glass => aero::gel(p, c, r, radius, c.accent, 0.0, 0.0, alpha),
        Skin::Neon => {
            p.add(drop_shadow(r, radius, 0, 8, fade(c.accent, 0.3 * alpha)));
            rounded(p, r, radius, &[(0.0, fade(mix(c.accent, WHITE, 0.35), alpha)), (1.0, fade(c.accent, alpha))]);
        }
        Skin::Metal => rounded(p, r, radius, &[(0.0, fade(c.accent2, alpha)), (1.0, fade(mix(c.accent, BLACK, 0.25), alpha))]),
        Skin::Crt => rounded(p, r, 0.0, &[(0.0, fade(c.accent, alpha)), (1.0, fade(c.accent, alpha))]),
        Skin::Flat | Skin::Pro | Skin::Paper => rounded(p, r, radius, &[(0.0, fade(c.accent, alpha)), (1.0, fade(c.accent, alpha))]),
    }
}

/// The part of a slider or switch that moves.
pub fn thumb(p: &Painter, c: &Palette, center: Pos2, size: f32, hover: f32, press: f32, alpha: f32) {
    let size = size + 0.8 * hover - 0.6 * press;
    let around = Rect::from_center_size(center, Vec2::splat(size * 2.0));
    let round = |k: Color32| {
        p.add(drop_shadow(around, size, 1, 4, Color32::from_black_alpha((85.0 * alpha) as u8)));
        rounded(p, around, size, &[(0.0, fade(k, alpha)), (1.0, fade(k, alpha))]);
    };
    match c.look.skin {
        Skin::Seven => {
            // The upright trackbar handle.
            let r = Rect::from_center_size(center, vec2(size * 1.25, size * 2.15));
            button(p, c, r, 2.0, hover, press, 1.0);
            if alpha < 1.0 {
                rounded(p, r, 2.0, &[(0.0, fade(c.panel, 1.0 - alpha)), (1.0, fade(c.panel, 1.0 - alpha))]);
            }
        }
        Skin::Flat | Skin::Pro => round(if c.dark { mix(c.text, c.accent, 0.12) } else { WHITE }),
        Skin::Paper => {
            round(c.panel);
            p.add(stroke(around, size, 1.5, fade(c.accent, alpha)));
        }
        Skin::Neon => {
            p.add(drop_shadow(around, size, 0, 8, fade(c.accent, 0.4 * alpha)));
            rounded(p, around, size, &[(0.0, fade(WHITE, alpha)), (1.0, fade(mix(c.accent, WHITE, 0.6), alpha))]);
        }
        Skin::Crt => {
            let r = Rect::from_center_size(center, vec2(size, size * 2.0));
            rounded(p, r, 0.0, &[(0.0, fade(mix(c.accent, WHITE, 0.3), alpha)), (1.0, fade(mix(c.accent, WHITE, 0.3), alpha))]);
        }
        Skin::Metal => aero::orb(p, center, size, mix(c.accent, c.accent2, 0.3 + 0.5 * hover), alpha),
        _ => aero::orb(p, center, size, Color32::from_rgb(0xdc, 0xe6, 0xec), alpha),
    }
}

/// The line of a menu under the pointer. Returns the colors to use on it.
pub fn menu_row(p: &Painter, c: &Palette, r: Rect, h: f32) -> Palette {
    let on = match c.look.skin {
        Skin::Dash | Skin::Crt => h,
        Skin::Seven => 0.0,
        _ => 0.4 * h,
    };
    row(p, c, r, h, on);
    on_row(c, h)
}

/// The main sentence of a dialog.
pub fn question(ui: &mut egui::Ui, c: &Palette, text: &str) {
    let ink = if c.look.skin == Skin::Seven { hex(0x003399) } else { title_ink(c) };
    let text = title(c, &crate::lang::t(text));
    ui.label(egui::RichText::new(text).font(title_font(c, 17.5)).color(ink));
}

/// A panel in the small pictures of themes.
pub fn mini(p: &Painter, c: &Palette, r: Rect) {
    let radius = c.look.corner * 0.3;
    let flat = |k: Color32| [(0.0, k), (1.0, k)];
    match c.look.skin {
        Skin::Seven => {
            rounded(p, r, 2.5, &[(0.0, fade(WHITE, 0.85)), (0.3, fade(hex(0xc4dcf2), 0.8)), (1.0, fade(hex(0xc4dcf2), 0.75))]);
            p.add(stroke(r, 2.5, 1.0, fade(hex(0x14304c), 0.8)));
            p.rect_filled(r.shrink(3.0), 0.0, c.panel);
        }
        Skin::Dash => {
            let floor = Rect::from_min_size(pos2(r.left(), r.bottom()), vec2(r.width(), 5.0));
            rounded(p, floor, 1.0, &[(0.0, fade(WHITE, 0.6)), (1.0, Color32::TRANSPARENT)]);
            rounded(p, r, radius, &[(0.0, WHITE), (1.0, hex(0xd7dfd3))]);
            p.add(stroke(r, radius, 1.0, fade(hex(0x8f9a8b), 0.6)));
        }
        skin => {
            let line = match skin {
                Skin::Neon | Skin::Crt => c.accent,
                Skin::Metal => mix(c.accent, BLACK, 0.25),
                Skin::Flat | Skin::Pro | Skin::Paper => c.border,
                _ => mix(c.border, c.accent, 0.35),
            };
            rounded(p, r, radius, &flat(fade(c.panel, aero::GLASS)));
            p.add(stroke(r, radius, 1.0, line));
        }
    }
}

/// A big tile of the 2008 dashboard with a ball in it.
#[allow(clippy::too_many_arguments)]
pub fn big_tile(p: &Painter, c: &Palette, r: Rect, icon: Icon, hue: Hue, name: &str, hover: f32, on: f32, press: f32) {
    let r = r.shrink(1.0 + 1.5 * press);
    let lit = on.max(hover * 0.5);
    if lit > 0.0 {
        p.add(drop_shadow(r, 8.0, 0, 20, fade(c.accent2, 0.55 * lit)));
    }
    p.extend(pane_shapes(p.pixels_per_point(), c, r, Pane::Box));
    // Light from below, stronger under the chosen tile.
    let glow = Rect::from_min_max(pos2(r.left() + 1.0, r.center().y - 10.0), r.max - vec2(1.0, 1.0));
    rounded(p, glow, 7.0, &[(0.0, Color32::TRANSPARENT), (1.0, fade(c.accent2, 0.25 * hover + 0.3 * on))]);
    let ball = Rect::from_center_size(r.center() - vec2(0.0, 13.0), Vec2::splat(64.0 + 4.0 * lit));
    art::tile(p, c, ball, icon, hue, 1.0, lit);
    let bar = Rect::from_min_max(pos2(r.left() + 5.0, r.bottom() - 29.0), r.max - Vec2::splat(5.0));
    row(p, c, bar, 0.0, on);
    let ink = mix(c.text, c.on_accent, on);
    p.text(bar.center(), egui::Align2::CENTER_CENTER, name.to_lowercase(), super::widgets::regular(15.5), ink);
}

/// One of the four colored buttons of an Xbox 360 controller.
pub fn gem(p: &Painter, center: Pos2, r: f32, letter: &str, color: Color32) {
    aero::orb(p, center, r, color, 1.0);
    let font = super::widgets::bold(r * 1.45);
    p.text(center + vec2(0.0, 0.8), egui::Align2::CENTER_CENTER, letter, font.clone(), fade(mix(color, BLACK, 0.6), 0.8));
    p.text(center, egui::Align2::CENTER_CENTER, letter, font, WHITE);
    p.circle_stroke(center, r + 0.5, Stroke::new(1.0, fade(WHITE, 0.85)));
}

/// A ring of light in four quarters. `turn` is how far it has spun, `lit` how many quarters glow.
pub fn ring(p: &Painter, center: Pos2, r: f32, turn: f32, lit: f32, light: Color32) {
    let around = Rect::from_center_size(center, Vec2::splat(r * 2.0));
    p.add(drop_shadow(around, r, 1, 6, Color32::from_black_alpha(110)));
    rounded(p, around, r, &[(0.0, WHITE), (0.45, hex(0xd3d9d6)), (0.55, hex(0xaab3af)), (1.0, hex(0xeef1ef))]);
    let track = r * 0.74;
    for i in 0..4 {
        let from = -std::f32::consts::PI + i as f32 * std::f32::consts::FRAC_PI_2 + turn;
        let arc: Vec<_> = (0..=10).map(|k| center + Vec2::angled(from + 0.13 + 1.31 * k as f32 / 10.0) * track).collect();
        let on = (lit - i as f32).clamp(0.0, 1.0);
        if on > 0.0 {
            p.add(Shape::line(arc.clone(), Stroke::new(r * 0.42, fade(light, 0.35 * on))));
        }
        p.add(Shape::line(arc, Stroke::new(r * 0.2, mix(hex(0x98a29d), mix(light, WHITE, 0.25), on))));
    }
}

/// Fills part of a quiet button, to show progress.
pub fn progress(p: &Painter, c: &Palette, r: Rect, radius: f32) {
    let k = if c.look.skin == Skin::Seven { hex(0x4fd05c) } else { c.accent };
    rounded(p, r, radius, &[(0.0, fade(k, 0.16)), (0.5, fade(k, 0.26)), (1.0, fade(k, 0.42))]);
}

#[cfg(test)]
mod tests {
    use super::{
        super::theme::{self, ACCENTS, contrast},
        *,
    };

    #[test]
    fn words_stay_readable_on_buttons_and_chosen_rows() {
        for name in ["Xbox 360", "Windows 7"] {
            let accents = [None, Some([255, 235, 60]), Some([20, 20, 90]), Some([255, 255, 255])];
            for accent in accents.into_iter().chain(ACCENTS.iter().map(|a| Some(*a))) {
                let c = theme::find(name, accent);
                for (lift, press) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)] {
                    for (_, k) in system_face(&c, lift, press) {
                        let got = contrast(c.text, k);
                        assert!(got >= 4.5, "{name} {accent:?} button {lift} {press}: {got}");
                    }
                }
                let row = if name == "Xbox 360" { dash_bar(&c) } else { tones(&c, 0xe0edfb, 0xe0edfb, 0xc0daf8, 0xc0daf8) };
                for (_, k) in &row[1..3] {
                    let got = contrast(on_row(&c, 1.0).text, *k);
                    assert!(got >= 4.5, "{name} {accent:?} row: {got}");
                }
            }
        }
    }
}
