//! Icons. The artwork is in `symbols` and `glyphs`. Here every theme gives it a material: carved
//! silver, colored objects, gel, neon tubes, engraved gold. Pictures are painted once per size and
//! kept as textures, so showing them costs no more than showing a letter.

use super::{
    glyphs::{self, Glyph},
    raster::{BLACK, Canvas, Field, Ink, Shape, WHITE, cover, ink, round_box, smooth},
    symbols::{self, Layer},
    theme::{Palette, fade},
};
use egui::{Color32, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2, mutex::Mutex, pos2, vec2};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Studio,
    Themes,
    Settings,
    Game,
    Window,
    Screen,
    Webcam,
    Image,
    Text,
    Color,
    Sound,
    Files,
    Replay,
    Keys,
    Access,
    Live,
    Globe,
}

/// What a theme makes its icons of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IconSet {
    /// A silver ball in a chrome ring, the symbol carved out and lit from within.
    Sphere,
    /// Shaded full-color objects.
    Object,
    /// White symbols on wet gel tiles.
    Gel,
    /// Rounder, see-through gel, like a sweet.
    Candy,
    /// White symbols on flat square tiles.
    Flat,
    /// Black glass with colored light below.
    Orb,
    /// Inside a soap bubble.
    Bubble,
    /// Glass tubes full of light.
    Neon,
    /// Hard squares.
    Pixel,
    /// Engraved in metal.
    Metal,
    /// Glowing cracks in dark stone.
    Molten,
    /// A dark disc with light around its edge.
    Eclipse,
    /// On a leaf.
    Leaf,
    /// Pressed into stitched leather.
    Leather,
    /// On a five-petaled flower.
    Blossom,
    /// An ink stamp.
    Stamp,
    /// Cut ice.
    Ice,
    /// The bare symbol, running from one accent to the other.
    Duo,
    /// Frosted glass.
    Frost,
    /// Behind thick glass in a riveted ring.
    Porthole,
    /// Lines over a dab of highlighter.
    Marker,
    /// Lines on a soft tile.
    Soft,
    /// Lines, nothing else.
    Line,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hue {
    Blue,
    Green,
    Orange,
    Pink,
    Purple,
    Teal,
    Steel,
    Red,
}

/// The colors an icon is painted with.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Paints {
    color: Color32,
    accent: Color32,
    accent2: Color32,
    panel: Color32,
    text: Color32,
    dark: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Tile { icon: Icon, set: IconSet, px: u16, lit: bool, paints: Paints },
    Sign { glyph: Glyph, set: Pen, px: u16 },
}

/// How small signs are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
enum Pen {
    #[default]
    Light,
    Firm,
    Color,
    Pixel,
    Glow,
}

#[derive(Default)]
struct Cache {
    pictures: HashMap<Key, (TextureHandle, u64)>,
}

/// More pictures than one page ever shows.
const KEEP: usize = 400;

fn picture(ctx: &Context, key: Key, paint: impl FnOnce() -> Canvas) -> egui::TextureId {
    let cache = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Cache>>>(Id::unique("icon cache")).clone());
    let mut cache = cache.lock();
    let now = ctx.cumulative_frame_nr();
    if let Some((t, used)) = cache.pictures.get_mut(&key) {
        *used = now;
        return t.id();
    }
    if cache.pictures.len() >= KEEP {
        // What the frame before this one showed may still be on its way to the screen.
        cache.pictures.retain(|_, (_, used)| *used + 2 > now);
    }
    let t = ctx.load_texture("icon", paint().image(), TextureOptions::LINEAR);
    let id = t.id();
    cache.pictures.insert(key, (t, now));
    id
}

/// Tells signs which theme they are drawn for. Call once per frame, before anything else.
pub fn begin(ctx: &Context, c: &Palette) {
    let pen = match c.look.icons {
        IconSet::Object => Pen::Color,
        IconSet::Pixel => Pen::Pixel,
        IconSet::Neon => Pen::Glow,
        IconSet::Line | IconSet::Soft | IconSet::Marker | IconSet::Frost | IconSet::Duo | IconSet::Ice => Pen::Light,
        _ => Pen::Firm,
    };
    ctx.data_mut(|d| d.insert_temp(Id::unique("icon pen"), pen));
}

const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// Draws a small sign, `size` points across.
pub fn sign(p: &Painter, center: Pos2, glyph: Glyph, size: f32, color: Color32) {
    let ctx = p.ctx();
    let scale = p.pixels_per_point();
    let pen: Pen = ctx.data(|d| d.get_temp(Id::unique("icon pen"))).unwrap_or_default();
    let px = (size * scale).round().max(4.0) as u16;
    let id = picture(ctx, Key::Sign { glyph, set: pen, px }, || paint_sign(glyph, pen, px as usize));
    // Pixel for pixel, or thin lines turn soft.
    let across = (px as usize + 2 * room(px as usize)) as f32 / scale;
    let corner = ((center - Vec2::splat(across / 2.0)).to_vec2() * scale).round() / scale;
    let colored = pen == Pen::Color && (glyphs::color(glyph).is_some() || glyphs::twin(glyph).is_some());
    let tint = if colored { Color32::from_white_alpha(color.a()) } else { color };
    p.image(id, Rect::from_min_size(corner.to_pos2(), Vec2::splat(across)), WHOLE, tint);
}

/// Pixels around a sign for glows and shadows.
fn room(px: usize) -> usize {
    (px / 6).max(2)
}

fn paint_sign(glyph: Glyph, pen: Pen, px: usize) -> Canvas {
    let n = px + 2 * room(px);
    let half = px as f32 / 2.0;
    let mut c = Canvas::new(n);
    if pen == Pen::Color {
        if let Some(layers) = glyphs::color(glyph).or(glyphs::twin(glyph).map(symbols::color)) {
            object(&mut c, layers, half * 1.06);
            c.shadow(1.0, 2.0, BLACK.a(0.22));
            return c;
        }
    }
    let weight = match pen {
        Pen::Light => 0.92,
        Pen::Pixel => 1.15,
        _ => 1.12,
    };
    let f = Field::of(n, half, glyphs::line(glyph), weight);
    if pen == Pen::Glow {
        c.paint(half, |x, y, _, _| (WHITE, 0.5 * (-f.at(x, y).max(0.0) / (px as f32 * 0.1)).exp()));
    }
    c.paint(half, |x, y, _, _| (WHITE, cover(f.at(x, y))));
    if pen == Pen::Pixel {
        c.pixelate((px / 16).max(1));
    }
    c
}

/// Draws a main icon in the theme's own style. `alpha` dims it, `lit` lights it up.
pub fn tile(p: &Painter, c: &Palette, r: Rect, icon: Icon, hue: Hue, alpha: f32, lit: f32) {
    let scale = p.pixels_per_point();
    let px = (r.width() * scale).round().max(6.0) as u16;
    let [accent, accent2, panel, text] = c.art;
    let paints = Paints { color: c.hue(hue), accent, accent2, panel, text, dark: c.dark };
    let set = c.look.icons;
    let pad = pad(px as usize);
    let across = (px as usize + 2 * pad) as f32 / scale;
    let corner = ((r.center() - Vec2::splat(across / 2.0)).to_vec2() * scale).round() / scale;
    let at = Rect::from_min_size(corner.to_pos2(), Vec2::splat(across));
    for (lit, alpha) in [(false, alpha), (true, alpha * lit)] {
        if alpha > 0.0 {
            let key = Key::Tile { icon, set, px, lit, paints };
            let id = picture(p.ctx(), key, || paint_tile(icon, set, px as usize, lit, &paints));
            p.image(id, at, WHOLE, fade(Color32::WHITE, alpha));
        }
    }
}

/// Pixels around a tile for glows and shadows.
fn pad(px: usize) -> usize {
    (px as f32 * 0.2).ceil() as usize
}

/// A vertical blend. Stops run from -1 (top) to 1 (bottom).
fn blend(stops: &[(f32, Ink)], v: f32) -> Ink {
    let i = stops.iter().position(|s| s.0 >= v).unwrap_or(stops.len() - 1).max(1);
    let (a, b) = (stops[i - 1], stops[i]);
    a.1.to(b.1, (v - a.0) / (b.0 - a.0))
}

/// Full-color artwork: every solid part gets a dark outline and a lit inner rim.
fn object(c: &mut Canvas, layers: &[Layer], half: f32) {
    let line = (half * 0.055).clamp(0.45, 1.6);
    for layer in layers {
        let (shape, top, bottom, solid) = match layer {
            Layer::Body(p, a, b) => (Shape::fill(p), ink(*a), ink(*b), true),
            Layer::Rod(p, w, a, b) => (Shape::stroke(p, *w), ink(*a), ink(*b), true),
            Layer::Flat(p, a, b) => (Shape::fill(p), ink(*a), ink(*b), false),
            Layer::Wire(p, w, a) => (Shape::stroke(p, *w), ink(*a), ink(*a), false),
            Layer::Shine(p, a, b) => (Shape::fill(p), WHITE.a(*a as f32 / 100.0), WHITE.a(*b as f32 / 100.0), false),
        };
        let f = Field::new(c.n, half, |p| shape.distance(p));
        // The gradient spans the shape, not the picture.
        let rows = |hit: &dyn Fn(usize) -> bool| (0..c.n).filter(|y| hit(*y)).fold((usize::MAX, 0), |(a, b), y| (a.min(y), b.max(y)));
        let (first, last) = rows(&|y| (0..c.n).any(|x| f.at(x, y) < 0.0));
        if first > last {
            continue;
        }
        let span = (last - first).max(1) as f32;
        c.paint(half, |x, y, _, _| {
            let d = f.at(x, y);
            let mut k = top.to(bottom, (y as f32 - first as f32) / span);
            if solid {
                let slope = f.slope(x, y);
                k = k.lighter(0.55 * cover((d + line * 2.0).abs() - line * 0.75) * (0.35 + 0.65 * slope.max(0.0)));
                k = k.to(bottom.darker(0.45), cover(-d - line * 0.75));
            }
            (k, cover(d))
        });
    }
}

struct Tile<'a> {
    c: Canvas,
    /// Half the tile, in pixels.
    half: f32,
    icon: Icon,
    k: &'a Paints,
}

impl Tile<'_> {
    fn field(&self, size: f32) -> Field {
        Field::of(self.c.n, self.half * size, symbols::solid(self.icon), 1.0)
    }

    fn lines(&self, size: f32, weight: f32) -> Field {
        let g = glyphs::ALL_MAIN.iter().find(|g| glyphs::twin(**g) == Some(self.icon)).unwrap();
        Field::of(self.c.n, self.half * size, glyphs::line(*g), weight)
    }

    /// Fills everything closer than the edge of `shape`, which gives distances with the tile being 1.
    fn body(&mut self, shape: impl Fn(f32, f32) -> f32, shade: impl Fn(f32, f32, f32) -> Ink) {
        let half = self.half;
        self.c.paint(half, |_, _, u, v| {
            let d = shape(u, v);
            (shade(u, v, d * half), cover(d * half))
        });
    }

    /// Light around a shape.
    fn halo(&mut self, shape: impl Fn(f32, f32) -> f32, reach: f32, color: Ink) {
        let half = self.half;
        self.c.paint(half, |_, _, u, v| (color, (-(shape(u, v) * half).max(0.0) / (half * reach)).exp() * smooth(1.4, 1.1, u.hypot(v))));
    }

    /// A symbol lying on the tile, with a soft shadow below it.
    fn symbol(&mut self, f: &Field, top: Ink, bottom: Ink, shadow: f32) {
        let (half, down) = (self.half, self.half * 0.07);
        if shadow > 0.0 {
            let soft = (half * 0.09).max(1.0);
            self.c.paint(half, |x, y, _, _| (BLACK, shadow * smooth(soft, -soft, f.near(x, y, 0.0, -down))));
        }
        self.c.paint(half, |x, y, _, v| (top.to(bottom, v * 0.9 + 0.5), cover(f.at(x, y))));
    }

    /// The curved reflection on the upper part of something wet.
    fn gloss(&mut self, shape: impl Fn(f32, f32) -> f32, edge: impl Fn(f32) -> f32, strength: (f32, f32)) {
        let half = self.half;
        let inset = 1.6 / half;
        self.c.paint(half, |_, _, u, v| {
            let d = (shape(u, v) + inset).max(v - edge(u));
            (WHITE.a(strength.0 + (strength.1 - strength.0) * smooth(-1.0, 0.1, v)), cover(d * half))
        });
    }
}

/// Between a square and a circle.
fn squircle(power: f32) -> impl Fn(f32, f32) -> f32 + Copy {
    move |u, v| (u.abs().powf(power) + v.abs().powf(power)).powf(1.0 / power) - 1.0
}

fn disc(u: f32, v: f32) -> f32 {
    u.hypot(v) - 1.0
}

fn boxed(r: f32) -> impl Fn(f32, f32) -> f32 + Copy {
    move |u, v| round_box(u, v, vec2(1.0, 1.0), r)
}

/// How brightly a ball is lit at a place, from about -1 to 1. The light is up and to the left.
fn ball(u: f32, v: f32) -> f32 {
    let z = (1.0 - u * u - v * v).max(0.0).sqrt();
    -0.32 * u - 0.72 * v + 0.61 * z
}

fn paint_tile(icon: Icon, set: IconSet, px: usize, lit: bool, k: &Paints) -> Canvas {
    let half = px as f32 / 2.0;
    let mut t = Tile { c: Canvas::new(px + 2 * pad(px)), half, icon, k };
    let color = Ink::from(k.color);
    let (accent, accent2, panel, text) = (Ink::from(k.accent), Ink::from(k.accent2), Ink::from(k.panel), Ink::from(k.text));
    let line = |d: f32, at: f32, width: f32| cover((d + at).abs() - width / 2.0);
    match set {
        IconSet::Sphere => sphere(&mut t, lit),
        IconSet::Object => {
            object(&mut t.c, symbols::color(icon), half * 1.02);
            t.c.shadow(half * 0.09, half * 0.16, BLACK.a(if k.dark { 0.55 } else { 0.34 }));
        }
        IconSet::Gel | IconSet::Candy => {
            let candy = set == IconSet::Candy;
            let shape = squircle(if candy { 2.7 } else { 4.6 });
            t.body(shape, |u, v, d| {
                let low = (1.0 - (u * 0.8).hypot(v - 1.05) * 0.85).max(0.0);
                let base = blend(&[(-1.0, color.lighter(0.22)), (0.05, color), (1.0, color.darker(0.12))], v);
                base.lighter(low * if candy { 0.75 } else { 0.5 })
                    .darker(0.38 * line(d, 0.5, 1.2))
                    .lighter(0.5 * line(d, 1.8, 1.1) * (0.55 - 0.45 * v))
            });
            let f = t.field(0.62);
            t.symbol(&f, WHITE, WHITE.to(color, 0.14), 0.32);
            t.gloss(shape, |u| -0.02 + 0.12 * u * u, if candy { (0.62, 0.08) } else { (0.5, 0.1) });
            t.c.shadow(half * 0.06, half * 0.12, BLACK.a(0.3));
        }
        IconSet::Flat => {
            t.body(boxed(0.1), |u, v, _| if u + v < 0.0 { color.lighter(0.09) } else { color });
            let f = t.field(0.62);
            t.symbol(&f, WHITE, WHITE, 0.0);
        }
        IconSet::Orb => {
            let glow = color.lighter(0.25);
            if lit {
                t.halo(disc, 0.12, glow.a(0.8));
            }
            t.body(disc, |u, v, d| {
                let r = u.hypot(v);
                let low = (1.0 - (u * 0.75).hypot(v - 0.95) * 0.95).max(0.0).powf(1.2);
                let glass = ink(0x0a1118).to(glow, low * if lit { 1.0 } else { 0.8 }).to(color, 0.28 * r);
                glass.to(blend(&[(-1.0, ink(0xe8f3fa)), (0.0, ink(0x5f7482)), (1.0, ink(0xb9cbd6))], v), line(d, half * 0.05, half * 0.085))
            });
            let f = t.field(0.56);
            t.symbol(&f, WHITE, WHITE.to(glow, 0.45), 0.5);
            t.gloss(|u, v| u.hypot(v) - 0.86, |u| -0.08 + 0.16 * u * u, (0.55, 0.06));
            t.c.shadow(half * 0.05, half * 0.12, BLACK.a(0.5));
        }
        IconSet::Bubble => {
            t.body(disc, |u, v, _| {
                let r = u.hypot(v);
                let film = color.lighter(0.12).to(color.lighter(0.62), smooth(0.62, 1.0, r));
                // A soap film turns other colors toward the lower right.
                let shimmer = smooth(0.55, 1.0, r) * smooth(0.1, 1.0, u * 0.6 + v * 0.7);
                film.to(accent2.lighter(0.35), shimmer * 0.75).a(0.86 + 0.14 * r)
            });
            let f = t.field(0.57);
            t.symbol(&f, WHITE, WHITE.to(color, 0.1), 0.3);
            t.body(|u, v| (u + 0.3).hypot((v + 0.56) * 1.7) - 0.4, |_, v, _| WHITE.a(0.85 * smooth(-0.1, -0.9, v)));
            t.body(|u, v| (u - 0.5).hypot(v - 0.62) - 0.1, |_, _, _| WHITE.a(0.7));
            t.c.shadow(half * 0.06, half * 0.14, BLACK.a(0.25));
        }
        IconSet::Neon => {
            let f = t.lines(0.86, 0.85);
            let tube = color.lighter(0.3);
            let reach = if lit { 0.2 } else { 0.13 };
            t.c.paint(half, |x, y, _, _| (tube, 0.75 * (-f.at(x, y).max(0.0) / (half * reach)).exp()));
            t.c.paint(half, |x, y, _, _| {
                let d = f.at(x, y);
                (tube.to(WHITE, smooth(0.4, -half * 0.07, d) * 0.9), cover(d))
            });
        }
        IconSet::Pixel => {
            let cell = (px / 17).max(1);
            let f = t.field(0.92);
            t.c.paint(half, |x, y, _, _| (accent, cover(f.at(x, y))));
            t.c.pixelate(cell);
            let glow = accent.a(0.28);
            t.c.shadow(0.0, half * 0.2, glow);
        }
        IconSet::Metal => {
            t.body(disc, |u, v, d| {
                // Brushed in circles, so light gathers in two opposite wedges.
                let sheen = (v.atan2(u) * 2.0 + 0.9).cos() * 0.5 + 0.5;
                let grain = ((u.hypot(v) * half * 2.1).sin() * 0.5 + 0.5) * 0.05;
                let face = ink(0x17140c).to(ink(0x4a4024), sheen * 0.75 + grain);
                let rim = accent.darker(0.45).to(accent2.lighter(0.35), sheen);
                face.to(rim, smooth(-half * 0.15, -half * 0.13, d)).darker(0.6 * line(d, half * 0.14, 1.2)).darker(0.4 * line(d, 0.4, 1.0))
            });
            let f = t.field(0.58);
            engrave(&mut t, &f, accent2.lighter(0.15), accent.darker(0.25), 0.9);
            if lit {
                t.c.paint(half, |x, y, _, _| (accent2, 0.35 * (-f.at(x, y).max(0.0) / (half * 0.1)).exp()));
            }
            t.c.shadow(half * 0.07, half * 0.12, BLACK.a(0.55));
        }
        IconSet::Molten => {
            let shape = squircle(3.4);
            if lit {
                t.halo(shape, 0.1, accent.a(0.7));
            }
            t.body(shape, |u, v, d| {
                let rock = ink(0x3b2620).to(ink(0x120a08), v * 0.5 + 0.5);
                let rough = ((u * 13.0).sin() * (v * 11.0 + u * 5.0).cos()) * 0.05;
                rock.lighter(0.04 + rough.max(0.0)).lighter(0.22 * line(d, 1.2, 1.4) * (0.5 - 0.5 * v)).to(accent, 0.3 * smooth(0.4, 1.2, v))
            });
            let f = t.field(0.6);
            t.c.paint(half, |x, y, _, _| (accent, 0.8 * (-f.at(x, y).max(0.0) / (half * 0.13)).exp()));
            t.c.paint(half, |x, y, _, v| {
                let d = f.at(x, y);
                let hot = blend(&[(-0.6, ink(0xfff3b8)), (0.1, accent2), (0.6, accent)], v);
                (hot.to(accent.darker(0.25), smooth(-half * 0.05, 0.3, d)), cover(d))
            });
            t.c.shadow(half * 0.06, half * 0.12, BLACK.a(0.5));
        }
        IconSet::Eclipse => {
            let far = if lit { 0.2 } else { 0.11 };
            t.halo(|u, v| u.hypot(v) - 0.86, far, accent.a(0.8));
            t.body(|u, v| u.hypot(v) - 0.88, |u, v, d| {
                let side = smooth(-0.6, 1.0, (u * 0.7 - v * 0.7) * 0.9);
                ink(0x14060a).to(ink(0x3a0d14), side).to(ink(0xffd9c8).to(accent, 0.35), smooth(-half * (0.03 + 0.12 * side), 0.0, d) * (0.35 + 0.65 * side))
            });
            let f = t.field(0.54);
            t.symbol(&f, ink(0xffe4dc), accent.lighter(0.25), 0.6);
        }
        IconSet::Leaf => {
            // Two pointed corners and two round ones.
            let shape = |u: f32, v: f32| round_box(u, v, vec2(0.98, 0.98), if u * v < 0.0 { 0.16 } else { 0.95 });
            t.body(shape, |u, v, d| {
                let vein = (u + v).abs() * 0.5;
                let ribs = ((u - v) * 9.0 - (u + v).abs() * 6.0).sin().max(0.0).powi(6);
                let base = blend(&[(-1.0, color.lighter(0.3)), (1.0, color.darker(0.28))], v);
                base.lighter(0.2 * smooth(0.05, 0.0, vein) + 0.1 * ribs).darker(0.3 * line(d, 0.5, 1.2)).lighter(0.35 * line(d, 1.8, 1.1) * (0.5 - 0.5 * v))
            });
            let f = t.field(0.58);
            t.symbol(&f, ink(0xfffdf0), ink(0xe9f2d6), 0.42);
            t.c.shadow(half * 0.07, half * 0.12, BLACK.a(0.4));
        }
        IconSet::Leather => {
            let shape = boxed(0.42);
            t.body(shape, |u, v, d| {
                let grain = ((u * half * 0.9).sin() * (v * half * 0.8 + u * 3.0).sin()) * 0.045;
                let base = blend(&[(-1.0, color.lighter(0.16)), (1.0, color.darker(0.34))], v);
                let stitch = line(d, half * 0.17, half * 0.055) * smooth(-0.1, 0.35, (v.atan2(u) * 14.0).sin());
                base.lighter(grain.max(0.0)).darker((-grain).max(0.0)).darker(0.35 * line(d, half * 0.03, half * 0.07)).to(ink(0xf3dfc2), stitch * 0.85)
            });
            let f = t.field(0.52);
            engrave(&mut t, &f, ink(0xffeed6), ink(0xe5c8a2), 0.55);
            t.c.shadow(half * 0.07, half * 0.12, BLACK.a(0.45));
        }
        IconSet::Blossom => {
            let shape = |u: f32, v: f32| {
                let a = v.atan2(u) + std::f32::consts::FRAC_PI_2;
                let wave = (a * 2.5).cos().abs();
                (u.hypot(v) - (0.8 + 0.24 * wave.powf(0.75))) * 0.86
            };
            t.body(shape, |u, v, d| {
                let r = u.hypot(v);
                let crease = (1.0 - ((v.atan2(u) + std::f32::consts::FRAC_PI_2) * 2.5).cos().abs()).powi(5) * smooth(0.3, 0.9, r);
                color.lighter(0.42).to(color, smooth(1.0, 0.1, r)).darker(0.16 * crease).lighter(0.4 * line(d, 1.4, 1.4)).to(color.darker(0.15), 0.5 * line(d, 0.3, 0.9))
            });
            let f = t.field(0.52);
            t.symbol(&f, WHITE, WHITE.to(color, 0.1), 0.28);
            t.c.shadow(half * 0.05, half * 0.12, color.darker(0.5).a(0.35));
        }
        IconSet::Stamp => {
            t.body(|u, v| u.hypot(v) - 0.97 + 0.012 * (v.atan2(u) * 9.0).sin(), |_, _, d| {
                // Ink never covers paper evenly.
                color.to(panel, line(d, half * 0.13, half * 0.05))
            });
            let f = t.field(0.54);
            t.symbol(&f, panel, panel, 0.0);
        }
        IconSet::Ice => {
            // A six-sided cut stone. Every side catches a different light.
            let side = |u: f32, v: f32| {
                (0..6).map(|i| (i as f32 / 6.0 * std::f32::consts::TAU + 0.5236, i)).map(|(a, i)| (u * a.cos() + v * a.sin(), i)).fold((-1.0, 0), |m, x| if x.0 > m.0 { x } else { m })
            };
            t.body(|u, v| side(u, v).0 - 0.92, |u, v, d| {
                let (far, i) = side(u, v);
                let facet = [0.18, 0.05, 0.3, 0.72, 0.95, 0.6][i as usize];
                let edge = color.lighter(0.25).to(WHITE, facet);
                let table = blend(&[(-0.7, WHITE.to(color, 0.1)), (0.7, color.lighter(0.55))], v + u * 0.25);
                table.to(edge, smooth(0.64, 0.66, far)).lighter(0.7 * line(d, half * 0.27, 1.0)).to(color.darker(0.1), 0.6 * line(d, 0.4, 1.0))
            });
            let f = t.field(0.5);
            t.c.paint(half, |x, y, _, _| (WHITE, 0.8 * cover(f.near(x, y, 0.0, -1.0))));
            t.symbol(&f, color.darker(0.1), color.darker(0.45), 0.0);
            t.c.shadow(half * 0.06, half * 0.12, color.darker(0.5).a(0.35));
        }
        IconSet::Duo => {
            let f = t.field(0.88);
            let (a, b) = if k.dark { (accent.lighter(0.12), accent2.lighter(0.05)) } else { (accent, accent2) };
            let glow = if lit { 0.6 } else { 0.28 };
            t.c.paint(half, |x, y, u, v| (a.to(b, (u + v) * 0.5 + 0.5), glow * (-f.at(x, y).max(0.0) / (half * 0.2)).exp()));
            t.c.paint(half, |x, y, u, v| {
                let d = f.at(x, y);
                (a.to(b, (u + v) * 0.5 + 0.5).lighter(0.45 * line(d, 1.0, 1.2) * f.slope(x, y).max(0.0)), cover(d))
            });
        }
        IconSet::Frost => {
            let shape = squircle(5.0);
            if lit {
                t.halo(shape, 0.1, accent.a(0.55));
            }
            t.body(shape, |u, v, d| {
                let tint = accent.to(accent2, (u + v) * 0.4 + 0.5).to(color, 0.45);
                panel.to(tint, 0.52 - 0.17 * v).lighter(0.4 * line(d, 0.9, 1.2) * (0.6 - 0.4 * v))
            });
            let f = t.field(0.58);
            t.symbol(&f, WHITE, WHITE.to(accent, 0.2), 0.35);
        }
        IconSet::Porthole => {
            t.body(disc, |u, v, d| {
                let sheen = blend(&[(-1.0, ink(0xe6eef2)), (-0.1, ink(0x8fa3ad)), (0.15, ink(0x4b5d67)), (1.0, ink(0xb7c7cf))], v);
                let a = (v.atan2(u) + std::f32::consts::FRAC_PI_8).rem_euclid(std::f32::consts::FRAC_PI_4) - std::f32::consts::FRAC_PI_8;
                let rivet = (a * 0.88).hypot(u.hypot(v) - 0.88) * half - half * 0.055;
                let ring = sheen.darker(0.55 * cover(rivet)).darker(0.45 * line(d, 0.4, 1.0));
                let depth = color.lighter(0.2).to(ink(0x021420), smooth(-0.9, 0.9, v)).to(BLACK, 0.55 * smooth(0.5, 0.78, u.hypot(v)));
                ring.to(depth, cover((u.hypot(v) - 0.76) * half)).darker(0.5 * line(u.hypot(v) * half, -half * 0.77, 1.3))
            });
            let f = t.field(0.46);
            let glow = accent.lighter(0.35);
            t.c.paint(half, |x, y, _, _| (glow, if lit { 0.7 } else { 0.35 } * (-f.at(x, y).max(0.0) / (half * 0.1)).exp()));
            t.symbol(&f, WHITE, glow, 0.0);
            t.gloss(|u, v| u.hypot(v) - 0.72, |u| -0.18 - 0.4 * u, (0.4, 0.05));
            t.c.shadow(half * 0.06, half * 0.12, BLACK.a(0.5));
        }
        IconSet::Marker => {
            t.body(|u, v| (u - 0.2).hypot(v - 0.2) - 0.7, |_, _, _| if lit { accent } else { accent.a(0.85) });
            let f = t.lines(0.84, 1.05);
            t.c.paint(half, |x, y, _, _| (panel, cover(f.at(x, y) - half * 0.07)));
            t.c.paint(half, |x, y, _, _| (text, cover(f.at(x, y))));
        }
        IconSet::Soft => {
            let base = panel.to(accent, if lit { 0.34 } else { 0.16 });
            t.body(squircle(4.6), |_, v, d| base.lighter(0.05 * (0.5 - 0.5 * v)).to(accent, 0.3 * line(d, 0.6, 1.1)));
            let f = t.lines(0.58, 1.05);
            let k = accent.to(text, if lit { 0.5 } else { 0.15 });
            t.symbol(&f, k, k, 0.0);
        }
        IconSet::Line => {
            let f = t.lines(0.8, 0.9);
            let k = if lit { accent } else { text.to(accent, 0.25) };
            t.symbol(&f, k, k, 0.0);
        }
    }
    t.c
}

/// Cuts a symbol into the surface: shade under its upper edge, light on its lower one.
fn engrave(t: &mut Tile, f: &Field, top: Ink, bottom: Ink, depth: f32) {
    let half = t.half;
    let edge = (half * 0.06).max(1.0);
    t.c.paint(half, |x, y, _, _| (WHITE, 0.4 * depth * cover(f.near(x, y, -0.4, -edge)) * (1.0 - cover(f.at(x, y)))));
    t.c.paint(half, |x, y, _, v| {
        let d = f.at(x, y);
        let shade = smooth(-edge * 2.2, 0.0, d) * f.slope(x, y).max(0.0);
        let light = smooth(-edge * 1.8, 0.0, d) * (-f.slope(x, y)).max(0.0);
        (top.to(bottom, v + 0.5).darker(0.62 * depth * shade).lighter(0.35 * depth * light), cover(d))
    });
}

/// The console generation of 2005: a sculpted silver ball whose symbol is an opening onto green light.
fn sphere(t: &mut Tile, lit: bool) {
    let half = t.half;
    let glow = Ink::from(t.k.accent2).to(ink(0xc8ff3c), 0.35);
    let deep = Ink::from(t.k.accent);
    if lit {
        t.halo(disc, 0.12, glow.a(0.9));
    }
    let f = t.field(0.58);
    const RING: f32 = 0.87;
    t.body(disc, |u, v, d| {
        let r = u.hypot(v);
        let chrome = blend(&[(-1.0, ink(0xffffff)), (-0.35, ink(0xc3caca)), (0.05, ink(0x7d8686)), (0.3, ink(0xaab2b2)), (1.0, ink(0xfbfcfc))], v + u * 0.25);
        let light = ball(u / RING, v / RING);
        let silver = blend(&[(-0.8, ink(0x5f6868)), (0.0, ink(0xa4adad)), (0.55, ink(0xdfe4e3)), (1.0, ink(0xffffff))], light);
        // Light from the ground comes back up on the underside.
        let silver = silver.lighter(0.5 * smooth(0.55, 0.86, r) * smooth(0.2, 1.0, v));
        chrome
            .to(silver, cover((r - RING) * half))
            .darker(0.5 * cover(((r - RING) * half).abs() - 0.7))
            .darker(0.45 * cover((d + 0.4).abs() - 0.5))
    });
    let reach = half * if lit { 0.13 } else { 0.075 };
    t.c.paint(half, |x, y, u, v| {
        (glow, if lit { 0.85 } else { 0.45 } * (-f.at(x, y).max(0.0) / reach).exp() * cover((u.hypot(v) - RING) * half))
    });
    let edge = (half * 0.05).max(0.9);
    t.c.paint(half, |x, y, _, v| {
        let d = f.at(x, y);
        let core = glow.lighter(if lit { 0.5 } else { 0.18 });
        let inside = deep.to(core, smooth(0.0, half * 0.13, -d) * 0.8 + 0.2 + 0.12 * v);
        // The thickness of the shell shows on the side the light comes from.
        let wall = smooth(-edge * 1.6, 0.0, d) * f.slope(x, y).max(0.0);
        (inside.to(ink(0x15300a), 0.8 * wall), cover(d))
    });
    t.gloss(|u, v| (u * 1.12).hypot(v + 0.05) - 0.76, |u| -0.2 + 0.25 * u * u, (0.62, 0.02));
    t.c.shadow(half * 0.07, half * 0.14, BLACK.a(0.42));
}

#[cfg(test)]
pub mod tests {
    use super::{super::theme::THEMES, *};

    pub const ICONS: [Icon; 17] = [
        Icon::Studio, Icon::Themes, Icon::Settings, Icon::Game, Icon::Window, Icon::Screen, Icon::Webcam, Icon::Image, Icon::Text,
        Icon::Color, Icon::Sound, Icon::Files, Icon::Replay, Icon::Keys, Icon::Access, Icon::Live, Icon::Globe,
    ];

    #[test]
    fn every_drawing_fills_its_place_and_none_are_alike() {
        let mut seen: Vec<(String, Vec<Color32>)> = Vec::new();
        let mut check = |name: String, c: Canvas| {
            let share = c.ink_share();
            assert!((0.05..0.95).contains(&share), "{name} covers {share}");
            let px = c.image().pixels().to_vec();
            for (other, old) in seen.iter().filter(|o| o.1.len() == px.len()) {
                assert!(*old != px, "{name} looks like {other}");
            }
            seen.push((name, px));
        };
        for icon in ICONS {
            let mut flat = Canvas::new(32);
            let f = Field::of(32, 16.0, symbols::solid(icon), 1.0);
            flat.paint(16.0, |x, y, _, _| (WHITE, cover(f.at(x, y))));
            check(format!("{icon:?}"), flat);
            let mut full = Canvas::new(33);
            object(&mut full, symbols::color(icon), 16.0);
            check(format!("{icon:?} in color"), full);
        }
        for g in glyphs::ALL {
            check(format!("{g:?} sign"), paint_sign(g, Pen::Light, 20));
            assert!(glyphs::color(g).is_some() || glyphs::twin(g).is_some() || g == Glyph::Chevron, "{g:?} has no color");
        }
    }

    #[test]
    fn old_pictures_are_dropped() {
        let ctx = Context::default();
        let count = |ctx: &Context| {
            let c = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Cache>>>(Id::unique("icon cache")).clone());
            c.lock().pictures.len()
        };
        for frame in 0..60 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let c = THEMES[frame % THEMES.len()].palette();
                for icon in ICONS {
                    let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(8.0 + (frame / 28) as f32));
                    tile(ui.painter(), &c, r, icon, Hue::Blue, 1.0, 0.0);
                }
            });
            out.textures_delta.clear();
        }
        assert!(count(&ctx) <= KEEP + ICONS.len(), "{} pictures", count(&ctx));
    }

    /// With KESTREL_SHOTS set to a folder, saves every icon in every theme to look at.
    #[test]
    fn sheet() {
        let Ok(dir) = std::env::var("KESTREL_SHOTS") else { return };
        let hues = [Hue::Blue, Hue::Pink, Hue::Steel, Hue::Green, Hue::Blue, Hue::Teal, Hue::Purple, Hue::Orange, Hue::Steel, Hue::Pink, Hue::Green, Hue::Orange, Hue::Purple, Hue::Teal, Hue::Pink, Hue::Red, Hue::Blue];
        const CELL: usize = 84;
        let mut threads = Vec::new();
        for (part, themes) in THEMES.chunks(7).enumerate() {
            let dir = dir.clone();
            threads.push(std::thread::spawn(move || {
                let (w, h) = (CELL * 18, CELL * themes.len());
                let mut out = vec![Color32::BLACK; w * h];
                for (row, theme) in themes.iter().enumerate() {
                    let c = theme.palette();
                    out[row * CELL * w..(row + 1) * CELL * w].fill(c.panel);
                    let [accent, accent2, panel, text] = c.art;
                    for col in 0..18 {
                        let (i, lit) = if col == 17 { (0, true) } else { (col, false) };
                        let paints = Paints { color: c.hue(hues[i]), accent, accent2, panel, text, dark: c.dark };
                        let pic = paint_tile(ICONS[i], c.look.icons, 56, lit, &paints);
                        let image = pic.image();
                        let off = (CELL - pic.n) / 2;
                        for y in 0..pic.n {
                            for x in 0..pic.n {
                                let s = image.pixels()[y * pic.n + x];
                                let d = &mut out[(row * CELL + off + y) * w + col * CELL + off + x];
                                *d = d.blend(s);
                            }
                        }
                    }
                }
                save(&format!("{dir}/icons-{part}.bmp"), w, h, &out);
            }));
        }
        // Signs, large and at their usual size.
        let (w, h) = (46 * 40, 5 * 60);
        let mut out = vec![Color32::from_gray(0xf0); w * h];
        for (row, (pen, px)) in [(Pen::Light, 30), (Pen::Color, 32), (Pen::Color, 16), (Pen::Light, 15), (Pen::Pixel, 15)].into_iter().enumerate() {
            for (col, g) in glyphs::ALL.into_iter().enumerate() {
                let pic = paint_sign(g, pen, px);
                let image = pic.image();
                for y in 0..pic.n {
                    for x in 0..pic.n {
                        let s = image.pixels()[y * pic.n + x];
                        let s = if pen == Pen::Color { s } else { Color32::from_black_alpha(s.a()) };
                        let d = &mut out[(row * 60 + 10 + y) * w + col * 40 + 1 + x.min(38)];
                        *d = d.blend(s);
                    }
                }
            }
        }
        save(&format!("{dir}/signs.bmp"), w, h, &out);
        threads.into_iter().for_each(|t| t.join().unwrap());
    }

    fn save(path: &str, w: usize, h: usize, px: &[Color32]) {
        let mut out = b"BM".to_vec();
        for v in [54 + px.len() as u32 * 4, 0, 54, 40, w as u32, (h as u32).wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        px.iter().for_each(|c| out.extend([c.b(), c.g(), c.r(), 255]));
        std::fs::write(path, out).unwrap();
    }
}
