//! Icons. The drawings are in `symbols` and `glyphs`. Here every theme gives them its finish:
//! lines, two tones, tiles, glass, metal. Pictures are painted once per size and kept as textures,
//! so showing them costs no more than showing a letter.

pub use crate::model::IconSet;
use super::{
    glyphs::{self, Glyph},
    raster::{BLACK, Canvas, Field, Ink, Op, WHITE, cover, ink, round_box, smooth},
    symbols,
    theme::{Palette, fade},
};
use egui::{Color32, Context, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2, mutex::Mutex, pos2, vec2};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Studio,
    Themes,
    Settings,
    Sliders,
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

/// The colors and corners an icon is painted with.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Paints {
    color: Color32,
    accent: Color32,
    accent2: Color32,
    panel: Color32,
    text: Color32,
    dark: bool,
    /// Corner radius of tiles, in hundredths of half their size.
    round: u8,
}

impl Paints {
    fn new(c: &Palette, hue: Hue) -> Self {
        let [accent, accent2, panel, text] = c.art;
        let round = (12.0 + c.look.corner * 3.2).min(62.0) * (c.look.corner > 0.0) as u8 as f32;
        Self { color: c.hue(hue), accent, accent2, panel, text, dark: c.dark, round: round as u8 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Tile { icon: Icon, set: IconSet, px: u16, lit: bool, paints: Paints },
    Sign { glyph: Glyph, set: Pen, px: u16 },
}

/// How small signs are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
enum Pen {
    Light,
    #[default]
    Firm,
    Pixel,
    Glow,
}

#[derive(Default)]
struct Cache {
    pictures: HashMap<Key, (TextureHandle, u64)>,
}

/// More pictures than one page ever shows.
const KEEP: usize = 500;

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
        IconSet::Pixel => Pen::Pixel,
        IconSet::Neon => Pen::Glow,
        IconSet::Line | IconSet::TwoTone | IconSet::Outline | IconSet::Glass => Pen::Light,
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
    p.image(id, Rect::from_min_size(corner.to_pos2(), Vec2::splat(across)), WHOLE, color);
}

/// Pixels around a sign for its glow.
fn room(px: usize) -> usize {
    (px / 6).max(2)
}

fn paint_sign(glyph: Glyph, pen: Pen, px: usize) -> Canvas {
    let n = px + 2 * room(px);
    let half = px as f32 / 2.0;
    let mut c = Canvas::new(n);
    let weight = match pen {
        Pen::Light => 0.9,
        Pen::Pixel => 1.15,
        _ => 1.06,
    };
    let f = Field::of(n, half, &glyphs::line(glyph), weight);
    if pen == Pen::Glow {
        c.paint(half, |x, y, _, _| (WHITE, 0.3 * (-f.at(x, y).max(0.0) / (px as f32 * 0.09)).exp()));
    }
    c.paint(half, |x, y, _, _| (WHITE, cover(f.at(x, y))));
    if pen == Pen::Pixel {
        c.pixelate((px / 16).max(1));
    }
    c
}

/// Draws a main icon in the theme's own finish. `alpha` dims it, `lit` marks the chosen one.
pub fn tile(p: &Painter, c: &Palette, r: Rect, icon: Icon, hue: Hue, alpha: f32, lit: f32) {
    tile_as(p, c, c.look.icons, r, icon, hue, alpha, lit);
}

/// The same in any finish.
#[allow(clippy::too_many_arguments)]
pub fn tile_as(p: &Painter, c: &Palette, set: IconSet, r: Rect, icon: Icon, hue: Hue, alpha: f32, lit: f32) {
    let scale = p.pixels_per_point();
    let px = (r.width() * scale).round().max(6.0) as u16;
    let paints = Paints::new(c, hue);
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

struct Tile {
    c: Canvas,
    /// Half the tile, in pixels.
    half: f32,
    art: symbols::Art,
}

impl Tile {
    fn field(&self, ops: &[Op], size: f32, weight: f32) -> Field {
        Field::of(self.c.n, self.half * size, ops, weight)
    }

    fn solid(&self, size: f32) -> Field {
        self.field(self.art.solid, size, 1.0)
    }

    fn lines(&self, size: f32, weight: f32) -> Field {
        self.field(&[self.art.frame, self.art.detail].concat(), size, weight)
    }

    /// Fills everything closer than the edge of `shape`, which gives distances with the tile being 1.
    fn body(&mut self, shape: impl Fn(f32, f32) -> f32, shade: impl Fn(f32, f32, f32) -> Ink) {
        let half = self.half;
        self.c.paint(half, |_, _, u, v| {
            let d = shape(u, v);
            (shade(u, v, d * half), cover(d * half))
        });
    }

    /// Lays a drawing down in colors that depend on the place.
    fn draw(&mut self, f: &Field, color: impl Fn(f32, f32) -> Ink) {
        self.c.paint(self.half, |x, y, u, v| (color(u, v), cover(f.at(x, y))));
    }

    /// Light around a drawing.
    fn glow(&mut self, f: &Field, color: Ink, reach: f32) {
        let half = self.half;
        self.c.paint(half, |x, y, u, v| (color, (-f.at(x, y).max(0.0) / (half * reach)).exp() * smooth(1.38, 1.05, u.hypot(v))));
    }
}

fn disc(u: f32, v: f32) -> f32 {
    u.hypot(v) - 1.0
}

/// How much of a line of some width lies at a distance `at` pixels inside an edge.
fn line(d: f32, at: f32, width: f32) -> f32 {
    cover((d + at).abs() - width / 2.0)
}

/// How finely a tile is outlined at this size.
fn hair(half: f32) -> f32 {
    (half * 0.05).clamp(0.9, 2.2)
}

fn paint_tile(icon: Icon, set: IconSet, px: usize, lit: bool, k: &Paints) -> Canvas {
    let half = px as f32 / 2.0;
    let mut t = Tile { c: Canvas::new(px + 2 * pad(px)), half, art: symbols::art(icon) };
    let [color, accent, accent2, panel, text] = [k.color, k.accent, k.accent2, k.panel, k.text].map(Ink::from);
    let round = k.round as f32 / 100.0;
    let boxed = move |u: f32, v: f32| round_box(u, v, vec2(1.0, 1.0), round);
    let hair = hair(half);
    // Bare drawings need more room to look as large as tiles.
    const BARE: f32 = 0.78;
    // The accent, clear enough to draw thin lines with.
    let bright = if k.dark { accent.lighter(0.12) } else { accent.darker(0.06) };
    match set {
        IconSet::Line => {
            let f = t.lines(BARE, 0.92);
            t.draw(&f, |_, _| if lit { bright } else { text.to(panel, 0.12) });
        }
        IconSet::TwoTone => {
            let (frame, detail) = (t.field(t.art.frame, BARE, 0.96), t.field(t.art.detail, BARE, 0.96));
            t.draw(&frame, |_, _| if lit { text } else { text.to(panel, 0.16) });
            t.draw(&detail, |_, _| bright);
        }
        IconSet::Duotone => {
            let f = t.lines(BARE, 0.96);
            if !t.art.fill.is_empty() {
                let area = t.field(&[Op::Add(t.art.fill)], BARE, 1.0);
                t.draw(&area, |_, _| accent.a(if lit { 0.42 } else { 0.24 }));
            }
            t.draw(&f, |_, _| if lit { bright } else { bright.to(text, 0.25) });
        }
        IconSet::Solid => {
            let f = t.solid(BARE);
            t.draw(&f, |_, _| if lit { bright } else { text.to(panel, 0.18) });
        }
        IconSet::Gradient => {
            let f = t.solid(BARE);
            let (a, b) = if k.dark { (accent.lighter(0.1), accent2.lighter(0.04)) } else { (accent, accent2) };
            if lit && k.dark {
                t.glow(&f, a.a(0.28), 0.22);
            }
            t.draw(&f, |u, v| a.to(b, (u + v) * 0.62 + 0.5));
        }
        IconSet::Color if t.art.fill.is_empty() => {
            let f = t.solid(0.84);
            t.draw(&f, |_, v| color.lighter(0.12).to(color.darker(0.16), v * 0.7 + 0.5));
        }
        IconSet::Color => {
            // Area, then what sticks out of it, then the details in white.
            let (area, frame) = (t.field(&[Op::Add(t.art.fill)], 0.84, 1.0), t.field(t.art.frame, 0.84, 1.0));
            let detail = t.field(t.art.detail, 0.84, 1.0);
            let deep = color.darker(0.22);
            t.draw(&frame, |_, v| color.to(deep, v * 0.6 + 0.5));
            t.draw(&area, |_, v| color.lighter(0.22).to(color.darker(0.06), v * 0.7 + 0.5));
            let half = t.half;
            t.c.paint(half, |x, y, _, _| {
                let inside = cover(area.at(x, y));
                (deep.to(WHITE, inside), cover(detail.at(x, y)))
            });
            t.c.shadow(half * 0.05, half * 0.1, BLACK.a(if k.dark { 0.4 } else { 0.16 }));
        }
        IconSet::Soft => {
            let base = panel.to(accent, if lit { 0.3 } else { 0.15 });
            t.body(boxed, |_, _, _| base);
            let f = t.lines(0.54, 1.12);
            t.draw(&f, |_, _| if lit { bright.to(text, 0.35) } else { bright });
        }
        IconSet::Outline => {
            let edge = panel.to(text, 0.3).to(accent, if lit { 1.0 } else { 0.25 });
            let base = panel.to(accent, if lit { 0.16 } else { 0.03 });
            t.body(boxed, |_, _, d| base.to(edge, line(d, hair / 2.0, hair)));
            let f = t.lines(0.54, 1.04);
            t.draw(&f, |_, _| if lit { bright } else { text.to(panel, 0.1) });
        }
        IconSet::Inset => {
            let base = if k.dark { panel.darker(0.42) } else { panel.to(text, 0.07) };
            t.body(boxed, |_, v, d| {
                let shade = smooth(-half * 0.34, 0.0, d) * smooth(0.3, -1.0, v);
                let rim = line(d, hair / 2.0, hair) * smooth(-0.1, 1.0, v);
                base.darker(shade * if k.dark { 0.5 } else { 0.14 }).to(if k.dark { panel.lighter(0.2) } else { WHITE }, rim * 0.8)
            });
            let f = t.lines(0.54, 1.12);
            if lit {
                t.glow(&f, accent.a(0.3), 0.14);
            }
            t.draw(&f, |_, _| if lit { bright.lighter(if k.dark { 0.2 } else { 0.0 }) } else { bright });
        }
        IconSet::Tile | IconSet::Slab => {
            let (base, mark) = if set == IconSet::Tile {
                (color, WHITE)
            } else {
                (accent, Ink::from(super::theme::readable_on(k.accent)))
            };
            let base = if lit { base.lighter(0.08) } else { base };
            t.body(boxed, |_, v, d| base.lighter(0.09 - 0.09 * v).lighter(0.2 * line(d, hair / 2.0, hair) * smooth(0.2, -1.0, v)).darker(0.05 + 0.05 * v));
            let f = t.solid(0.54);
            t.draw(&f, |_, _| mark);
            t.c.shadow(half * 0.05, half * 0.1, BLACK.a(if k.dark { 0.35 } else { 0.18 }));
        }
        IconSet::Disc => {
            let base = if lit { color.lighter(0.1) } else { color };
            t.body(|u, v| disc(u, v) + 0.02, |_, v, _| base.lighter(0.05 - 0.05 * v).darker(0.05 + 0.05 * v));
            if lit {
                t.body(|u, v| (u.hypot(v) - 0.98).abs() - 0.03, |_, _, _| text.a(0.5));
            }
            let f = t.lines(0.52, 1.14);
            t.draw(&f, |_, _| WHITE);
        }
        IconSet::Glass => {
            let film = if k.dark { WHITE } else { accent };
            let strength = if lit { 0.2 } else { 0.1 };
            t.body(boxed, |u, v, d| {
                let rim = line(d, hair / 2.0, hair);
                let (edge, rim) = if k.dark { (WHITE.a(0.55), rim * smooth(1.6, -1.4, u + v)) } else { (accent.a(0.34), rim) };
                film.a(strength * (1.0 - 0.45 * v)).to(edge, rim)
            });
            let f = t.lines(0.54, 1.02);
            t.draw(&f, |_, v| if lit { bright.lighter(0.1) } else { text.to(bright, 0.25 + 0.25 * v) });
        }
        IconSet::Metal => {
            t.body(boxed, |u, v, d| {
                // Brushed sideways, with light gathering in one band across.
                let sheen = (-(v * 1.5 + u * 0.35 + 0.35).powi(2) * 3.0).exp();
                let grain = ((v * half * 2.4).sin() * 0.5 + 0.5) * 0.02;
                let face = panel.darker(0.25).to(accent.darker(0.62), 0.25 + 0.3 * sheen + grain);
                let rim = accent.darker(0.45).to(accent2.lighter(0.15), smooth(0.9, -1.0, v));
                face.to(rim, line(d, hair / 2.0, hair))
            });
            let f = t.solid(0.54);
            let edge = (half * 0.045).max(0.8);
            t.c.paint(half, |x, y, _, _| (BLACK, 0.55 * cover(f.near(x, y, 0.0, -edge))));
            t.draw(&f, |_, v| accent2.lighter(if lit { 0.35 } else { 0.12 }).to(accent.darker(0.12), v * 0.9 + 0.5));
            t.c.shadow(half * 0.06, half * 0.1, BLACK.a(0.4));
        }
        IconSet::Silver => {
            // A round button of brushed aluminum with a thin turned edge.
            t.body(|u, v| disc(u, v) + 0.03, |u, v, d| {
                let face = ink(0xffffff).to(ink(0xc3cac5), v * 0.55 + 0.45);
                let rim = ink(0x8f9993).to(ink(0xf4f7f5), smooth(-0.8, 0.9, v + 0.2 * u));
                face.to(rim, smooth(-half * 0.13, -half * 0.11, d)).to(ink(0x7c8680), 0.8 * line(d, 0.5, 1.0))
            });
            if lit {
                t.body(|u, v| (u.hypot(v) - 0.91).abs() - 0.045, |_, _, _| accent2);
            }
            let f = t.solid(0.5);
            t.draw(&f, |_, v| if lit { accent.lighter(0.06) } else { ink(0x59625c).to(accent, 0.55) }.darker(0.08 * v));
            t.c.shadow(half * 0.06, half * 0.12, BLACK.a(0.26));
        }
        IconSet::Neon => {
            let f = t.lines(BARE, 0.9);
            let tube = if lit { accent2 } else { accent }.lighter(0.25);
            t.glow(&f, tube.a(if lit { 0.5 } else { 0.3 }), 0.13);
            t.draw(&f, |_, _| tube.lighter(0.35));
        }
        IconSet::Pixel => {
            let f = t.solid(0.84);
            t.draw(&f, |_, _| accent);
            t.c.pixelate((px / 17).max(1));
        }
    }
    t.c
}

#[cfg(test)]
pub mod tests {
    use super::{super::theme::THEMES, *};

    pub const ICONS: [Icon; 18] = [
        Icon::Studio, Icon::Themes, Icon::Settings, Icon::Sliders, Icon::Game, Icon::Window, Icon::Screen, Icon::Webcam, Icon::Image, Icon::Text,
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
            for set in [IconSet::Line, IconSet::Solid, IconSet::Duotone, IconSet::Color] {
                let paints = Paints::new(&THEMES[0].palette(), Hue::Blue);
                check(format!("{icon:?} {set:?}"), paint_tile(icon, set, 32, false, &paints));
            }
        }
        for g in glyphs::ALL {
            check(format!("{g:?} sign"), paint_sign(g, Pen::Light, 20));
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
        let hues = [Hue::Blue, Hue::Pink, Hue::Steel, Hue::Steel, Hue::Green, Hue::Blue, Hue::Teal, Hue::Purple, Hue::Orange, Hue::Steel, Hue::Pink, Hue::Green, Hue::Orange, Hue::Purple, Hue::Teal, Hue::Pink, Hue::Red, Hue::Blue];
        const CELL: usize = 84;
        let mut threads = Vec::new();
        for (part, themes) in THEMES.chunks(7).enumerate() {
            let dir = dir.clone();
            threads.push(std::thread::spawn(move || {
                let (w, h) = (CELL * 19, CELL * themes.len());
                let mut out = vec![Color32::BLACK; w * h];
                for (row, theme) in themes.iter().enumerate() {
                    let c = theme.palette();
                    out[row * CELL * w..(row + 1) * CELL * w].fill(c.panel);
                    for col in 0..19 {
                        let (i, lit) = if col == 18 { (0, true) } else { (col, false) };
                        let paints = Paints::new(&c, hues[i]);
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
        let (w, h) = (glyphs::ALL.len() * 40, 4 * 60);
        let mut out = vec![Color32::from_gray(0xf0); w * h];
        for (row, (pen, px)) in [(Pen::Light, 30), (Pen::Firm, 30), (Pen::Light, 15), (Pen::Firm, 15)].into_iter().enumerate() {
            for (col, g) in glyphs::ALL.into_iter().enumerate() {
                let pic = paint_sign(g, pen, px);
                let image = pic.image();
                for y in 0..pic.n {
                    for x in 0..pic.n {
                        let s = image.pixels()[y * pic.n + x];
                        let s = Color32::from_black_alpha(s.a());
                        let d = &mut out[(row * 60 + 10 + y) * w + col * 40 + 1 + x.min(38)];
                        *d = d.blend(s);
                    }
                }
            }
        }
        save(&format!("{dir}/signs.bmp"), w, h, &out);
        threads.into_iter().for_each(|t| t.join().unwrap());
    }

    pub fn save(path: &str, w: usize, h: usize, px: &[Color32]) {
        let mut out = b"BM".to_vec();
        for v in [54 + px.len() as u32 * 4, 0, 54, 40, w as u32, (h as u32).wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        px.iter().for_each(|c| out.extend([c.b(), c.g(), c.r(), 255]));
        std::fs::write(path, out).unwrap();
    }
}
