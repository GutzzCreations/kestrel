//! Color themes.

use super::{
    aero::{GLASS, SHINE},
    art::{Hue, IconSet},
};
use crate::model::{Backdrop, Corners, UiSettings};
use egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Style, Visuals, vec2};

/// How panels, buttons, rows and menus are built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Skin {
    /// Glossy glass panes.
    Glass,
    /// The 2008 Xbox 360 dashboard: bright tiles standing on a mirror floor, green selection.
    Dash,
    /// Windows 7: glass window frames around white pages.
    Seven,
    /// Solid color, no shine.
    Flat,
    /// Glowing outlines on the dark.
    Neon,
    /// A character screen.
    Crt,
    /// Dark metal with polished edges.
    Metal,
    /// Sheets of paper.
    Paper,
    /// Solid panels with a header strip, like editing software.
    Pro,
}

/// What is drawn behind the panels. All of it stays quiet, so the panels lead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    /// Nothing but the background gradient.
    Plain,
    /// Soft light from two corners.
    Glow,
    /// Broad patches of color flowing into each other.
    Mesh,
    /// Layered swells along the bottom.
    Waves,
    /// A clear sky with light swells of green below.
    Sky,
    /// Two ribbons of light.
    Ribbon,
    /// Beams of light on deep blue.
    Beams,
    /// Diagonal planes.
    Slant,
    /// A fine square grid.
    Grid,
    /// A field of small dots.
    Dots,
    /// Height lines, as on a map.
    Contour,
    /// Soft silver light over a mirror floor.
    Dash,
    /// A grid running to the horizon.
    Horizon,
    /// Screen scanlines.
    Scan,
    /// A few stars in colored haze.
    Stars,
}

/// The shapes and materials of a theme, apart from its colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub scene: Scene,
    pub icons: IconSet,
    pub skin: Skin,
    /// Corner radius of panels.
    pub corner: f32,
    /// Corner radius of buttons. Large values make pills.
    pub button: f32,
    /// 0 is flat, 1 is wet.
    pub gloss: f32,
    /// How far icon colors lean toward the accent.
    pub tint: f32,
    /// Panels let nothing through.
    pub solid: bool,
    /// How much of the scene shows, 0 to 1.
    pub scenery: f32,
}

const fn look(scene: Scene, icons: IconSet, skin: Skin, corner: f32, button: f32, gloss: f32, tint: f32) -> Look {
    Look { scene, icons, skin, corner, button, gloss, tint, solid: false, scenery: 1.0 }
}

/// Every color the interface uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub look: Look,
    /// Accent, second accent, panel and text for icons. They change at once, not gradually.
    pub art: [Color32; 4],
    /// Window background, top to bottom.
    pub bg0: Color32,
    pub bg1: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub good: Color32,
    pub warn: Color32,
}

pub struct Theme {
    pub name: &'static str,
    pub blurb: &'static str,
    base: [u32; 7],
    dark: bool,
    look: Look,
}

const fn t(name: &'static str, blurb: &'static str, dark: bool, look: Look, base: [u32; 7]) -> Theme {
    Theme { name, blurb, base, dark, look }
}

/// Background start and end, panel, text, muted text, accent, second accent.
pub const THEMES: &[Theme] = &[
    t("Obsidian", "Near black, clear blue", true, look(Scene::Plain, IconSet::Solid, Skin::Pro, 7.0, 5.0, 0.0, 0.0), [0x0e0f12, 0x131418, 0x18191e, 0xf0f1f4, 0xa0a4ae, 0x5b8cff, 0x9aa7c4]),
    t("Studio Light", "Clean gray for daylight", false, look(Scene::Plain, IconSet::Color, Skin::Pro, 8.0, 6.0, 0.0, 0.0), [0xf1f2f4, 0xe6e8eb, 0xffffff, 0x1a1c20, 0x5c626d, 0x1463d8, 0x0d8f84]),
    t("Slate", "Blue gray, fine grid", true, look(Scene::Grid, IconSet::Duotone, Skin::Pro, 8.0, 6.0, 0.0, 0.2), [0x181c23, 0x1f252e, 0x222934, 0xe9edf3, 0x9fabbc, 0x6ea8ff, 0x7be0c3]),
    t("Porcelain", "White and quiet blue", false, look(Scene::Glow, IconSet::Line, Skin::Flat, 12.0, 10.0, 0.0, 0.2), [0xf6f7f9, 0xe9edf3, 0xffffff, 0x171b22, 0x596273, 0x3056d3, 0x7a5af5]),
    t("Broadcast", "Control room, signal red", true, look(Scene::Grid, IconSet::Inset, Skin::Pro, 3.0, 3.0, 0.0, 0.0), [0x0f1113, 0x16191c, 0x1c2024, 0xf1f3f5, 0xa3abb3, 0xff5a3c, 0x46c3ff]),
    t("Graphite", "Neutral and quiet", true, look(Scene::Plain, IconSet::TwoTone, Skin::Flat, 8.0, 7.0, 0.0, 0.3), [0x16171a, 0x1e2024, 0x222428, 0xecedef, 0xa3a7ae, 0x4fc3b0, 0x8fa8ff]),
    t("OLED Black", "True black, no glow", true, look(Scene::Plain, IconSet::Line, Skin::Flat, 8.0, 8.0, 0.0, 0.0), [0x000000, 0x000000, 0x0c0c0c, 0xf2f2f2, 0x9a9a9a, 0xf2f2f2, 0x8a8a8a]),
    t("Carbon", "Square and exact", true, look(Scene::Dots, IconSet::Outline, Skin::Pro, 0.0, 0.0, 0.0, 0.0), [0x121212, 0x1a1a1a, 0x1f1f1f, 0xf4f4f4, 0xa8a8a8, 0x4589ff, 0x08bdba]),
    t("Midnight", "Deep blue, violet edge", true, look(Scene::Glow, IconSet::Soft, Skin::Glass, 12.0, 9.0, 0.35, 0.25), [0x0b0e1a, 0x161c38, 0x151a2b, 0xe8ecfa, 0x98a2c3, 0x7d99ff, 0xa56cff]),
    t("Harbor", "Teal water, warm lamps", true, look(Scene::Waves, IconSet::TwoTone, Skin::Flat, 10.0, 8.0, 0.0, 0.2), [0x0d1b24, 0x14303c, 0x14262f, 0xe7f1f4, 0x9ab2bb, 0xf2b46a, 0x4fc1d6]),
    t("Nordic", "Slate and frost", true, look(Scene::Dots, IconSet::Soft, Skin::Flat, 10.0, 8.0, 0.0, 0.0), [0x232a36, 0x2d3748, 0x2e3644, 0xecf0f6, 0xaab6c8, 0x88c7d8, 0xa3be8c]),
    t("Steel", "Brushed and cool", true, look(Scene::Plain, IconSet::Metal, Skin::Metal, 4.0, 4.0, 0.5, 0.5), [0x14171a, 0x23282d, 0x1d2125, 0xeef2f5, 0xa5afb8, 0xa9bccb, 0xdfe8ee]),
    t("Mocha", "Warm and low contrast", true, look(Scene::Glow, IconSet::Inset, Skin::Flat, 10.0, 9.0, 0.0, 0.45), [0x1c1512, 0x2c211b, 0x2a201b, 0xf4e9df, 0xbba595, 0xd9a273, 0x8fbfa8]),
    t("Dusk", "Last light", true, look(Scene::Mesh, IconSet::Gradient, Skin::Glass, 14.0, 11.0, 0.3, 0.35), [0x1b1626, 0x3b2330, 0x272033, 0xf7ecef, 0xb9a5b4, 0xff9e7d, 0xc58bff]),
    t("Plum", "Soft violet evening", true, look(Scene::Mesh, IconSet::Soft, Skin::Flat, 14.0, 12.0, 0.0, 0.4), [0x1a1220, 0x2c1a34, 0x261b2e, 0xf5ecf8, 0xb8a5c2, 0xd48cf0, 0xff9fb8]),
    t("Crimson", "Dark with a red edge", true, look(Scene::Slant, IconSet::Slab, Skin::Pro, 5.0, 4.0, 0.0, 0.3), [0x141113, 0x21161a, 0x1f191c, 0xf7eef0, 0xb8a3a9, 0xf0485e, 0xffa3ad]),
    t("Blood Moon", "Red on black", true, look(Scene::Glow, IconSet::Outline, Skin::Glass, 8.0, 6.0, 0.35, 0.6), [0x120507, 0x2e070d, 0x1f0b0f, 0xfbe6e8, 0xc59aa0, 0xff6b7e, 0xff9a6b]),
    t("Ember", "Coals after dark", true, look(Scene::Glow, IconSet::Gradient, Skin::Glass, 10.0, 8.0, 0.35, 0.45), [0x1a0d0a, 0x33150d, 0x24140f, 0xfbeae2, 0xc4a193, 0xff7a3d, 0xffc24b]),
    t("Carbon Gold", "Black tie", true, look(Scene::Contour, IconSet::Metal, Skin::Metal, 6.0, 5.0, 0.6, 0.75), [0x100f0a, 0x211c10, 0x1b1912, 0xf5efdd, 0xb3a988, 0xe8b83a, 0xf5de8b]),
    t("Cobalt", "Navy with a yellow marker", true, look(Scene::Slant, IconSet::TwoTone, Skin::Flat, 5.0, 5.0, 0.2, 0.0), [0x0a1a33, 0x0f2d5c, 0x10264a, 0xe6f0ff, 0x9bb5db, 0xffc83d, 0x5cc8ff]),
    t("Solar", "Amber on deep teal", true, look(Scene::Contour, IconSet::Line, Skin::Flat, 8.0, 8.0, 0.0, 0.3), [0x04222b, 0x0a2f3a, 0x0b303b, 0xe9f0ea, 0x93a9a8, 0xe0a92e, 0x3fb8ad]),
    t("Forest", "Moss and bark", true, look(Scene::Contour, IconSet::Duotone, Skin::Glass, 12.0, 10.0, 0.25, 0.5), [0x0c150e, 0x17281a, 0x142018, 0xe6f2e6, 0x9bb59f, 0x7bc96a, 0xd4c45a]),
    t("Aurora", "Green light, cold sky", true, look(Scene::Ribbon, IconSet::Gradient, Skin::Glass, 14.0, 11.0, 0.35, 0.3), [0x061a1c, 0x12263f, 0x0e2429, 0xe2f7f3, 0x8fb5b0, 0x3de6a8, 0x5aa8ff]),
    t("Abyss", "A long way down", true, look(Scene::Waves, IconSet::Outline, Skin::Glass, 14.0, 10.0, 0.35, 0.45), [0x03121f, 0x062b42, 0x082033, 0xddf1ff, 0x86a9c2, 0x22b8f0, 0x1fe0c4]),
    t("Deep Reef", "Under the surface", true, look(Scene::Waves, IconSet::Slab, Skin::Glass, 16.0, 12.0, 0.4, 0.3), [0x0a6f8c, 0x022742, 0x05293f, 0xe8fbff, 0x9fcad8, 0x36cdf2, 0x63f0b4]),
    t("Nebula", "Purple haze, pink core", true, look(Scene::Stars, IconSet::Duotone, Skin::Neon, 12.0, 10.0, 0.3, 0.3), [0x0e0a1f, 0x2a1248, 0x1a1233, 0xefe8ff, 0xac9dd0, 0xa97dff, 0xff7ac8]),
    t("Synthwave", "Neon over the grid", true, look(Scene::Horizon, IconSet::Neon, Skin::Neon, 6.0, 6.0, 0.3, 0.1), [0x160b2e, 0x3a0f4a, 0x22123f, 0xfbe9ff, 0xc0a3db, 0xff5cab, 0x3ce0ff]),
    t("Terminal", "Phosphor green", true, look(Scene::Scan, IconSet::Pixel, Skin::Crt, 0.0, 0.0, 0.0, 1.0), [0x020a04, 0x05180b, 0x07150b, 0xc9ffd6, 0x74b587, 0x33ff77, 0xb6ff3c]),
    t("Vista Night", "Black glass, blue light", true, look(Scene::Ribbon, IconSet::Glass, Skin::Glass, 8.0, 5.0, 0.6, 0.15), [0x02070d, 0x0b3a4c, 0x0e1a24, 0xeaf6fc, 0xa3bccb, 0x45b8f0, 0x74e08c]),
    t("Xbox 360", "Big tiles, green light", false, look(Scene::Dash, IconSet::Silver, Skin::Dash, 8.0, 6.0, 0.5, 1.0), [0xfbfcfa, 0xd2dace, 0xfdfefd, 0x1d241a, 0x51604a, 0x457f06, 0x9fcf3a]),
    t("Windows 7", "Blue light and glass", false, look(Scene::Beams, IconSet::Color, Skin::Seven, 7.0, 3.0, 0.5, 0.0), [0x0f4c93, 0x2f8fd6, 0xffffff, 0x10202f, 0x4b5b6b, 0x1c68b8, 0x5cc3f5]),
    t("Frutiger Aero", "Clear sky, fresh green", false, look(Scene::Sky, IconSet::Disc, Skin::Glass, 12.0, 10.0, 0.6, 0.0), [0x4aa9e4, 0xd5effa, 0xf6fbff, 0x0b2a3f, 0x3b5d73, 0x0a74c9, 0x72c22e]),
    t("Frutiger Metro", "Flat tiles, bold color", false, look(Scene::Slant, IconSet::Tile, Skin::Flat, 0.0, 0.0, 0.15, 0.0), [0xffffff, 0xe2f0f5, 0xfcfeff, 0x17242d, 0x4a5d69, 0xc4216c, 0x1fb4dc]),
    t("Paper", "Ink on white", false, look(Scene::Plain, IconSet::Line, Skin::Paper, 4.0, 4.0, 0.0, 0.0), [0xf4f3ef, 0xe6e4dc, 0xffffff, 0x1e1d1a, 0x66635b, 0x2f5bd8, 0xd9582b]),
    t("Ivory", "Warm paper, brass ink", false, look(Scene::Contour, IconSet::TwoTone, Skin::Paper, 8.0, 8.0, 0.0, 0.4), [0xf7f3ea, 0xece5d6, 0xfffdf8, 0x2a251c, 0x6e6452, 0x8a5a1c, 0x2f6f63]),
    t("Sandstone", "Clay and sea glass", false, look(Scene::Slant, IconSet::Outline, Skin::Flat, 6.0, 6.0, 0.0, 0.3), [0xf0e6da, 0xe2d2bf, 0xfcf7f1, 0x2f241a, 0x6f5e4c, 0xa6502a, 0x2f7a78]),
    t("Arctic", "Bright and icy", false, look(Scene::Waves, IconSet::Glass, Skin::Glass, 12.0, 9.0, 0.5, 0.0), [0xeaf3fa, 0xd3e3f4, 0xfafdff, 0x10263a, 0x4f6b82, 0x0b6cad, 0x0aa394]),
    t("Lavender", "Pale violet, soft light", false, look(Scene::Mesh, IconSet::Duotone, Skin::Flat, 16.0, 13.0, 0.0, 0.3), [0xf1eefb, 0xe0daf5, 0xfcfbff, 0x231d38, 0x635b80, 0x6a4bc8, 0xc0508f]),
    t("Sakura", "Spring pink", false, look(Scene::Mesh, IconSet::Soft, Skin::Glass, 16.0, 12.0, 0.4, 0.35), [0xfdeef2, 0xf4d8e5, 0xfffafb, 0x3b1f2b, 0x84596b, 0xc22f68, 0x7c5cd6]),
    t("Mint", "Cool and airy", false, look(Scene::Dots, IconSet::Disc, Skin::Flat, 14.0, 12.0, 0.0, 0.65), [0xe6f6f0, 0xcfece2, 0xf9fefc, 0x12291f, 0x4c6b60, 0x0c7a5b, 0x2a7fb8]),
    t("Matcha", "Soft green daylight", false, look(Scene::Dots, IconSet::Slab, Skin::Paper, 12.0, 10.0, 0.0, 0.25), [0xeff4e6, 0xd9e6c6, 0xfbfdf6, 0x1f2b17, 0x5c6e4e, 0x47752a, 0xa0702a]),
    t("Moss", "Stone and lichen", false, look(Scene::Contour, IconSet::Solid, Skin::Flat, 10.0, 8.0, 0.0, 0.4), [0xe9ece4, 0xd7ddcf, 0xf8faf5, 0x20261c, 0x5b6552, 0x4b6b36, 0x94702c]),
    t("Lime Soda", "Bright citrus green", false, look(Scene::Waves, IconSet::Tile, Skin::Glass, 14.0, 11.0, 0.5, 0.55), [0xb4e06f, 0xeefad2, 0xfbfff3, 0x1b2b0c, 0x485e30, 0x397a10, 0x18a9cb]),
    t("Tangerine Gel", "Citrus and pink", false, look(Scene::Mesh, IconSet::Gradient, Skin::Glass, 14.0, 11.0, 0.45, 0.1), [0xffc888, 0xfff0d6, 0xfffaf3, 0x35190a, 0x735039, 0xc03f0b, 0xe03c86]),
];

/// Accents offered next to the custom picker.
pub const ACCENTS: &[[u8; 3]] = &[
    [0xff, 0x5c, 0x6c],
    [0xff, 0x8a, 0x3d],
    [0xf5, 0xc5, 0x42],
    [0x5f, 0xd0, 0x68],
    [0x2e, 0xd3, 0xb7],
    [0x3d, 0xb8, 0xff],
    [0x7d, 0x8b, 0xff],
    [0xb3, 0x7d, 0xff],
    [0xff, 0x72, 0xc0],
];

pub fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

pub fn fade(c: Color32, alpha: f32) -> Color32 {
    c.gamma_multiply(alpha.max(0.0))
}

fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// WCAG contrast ratio, 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Whichever of near-black and white reads better on `c`.
pub fn readable_on(c: Color32) -> Color32 {
    let ink = hex(0x101014);
    if contrast(ink, c) >= contrast(Color32::WHITE, c) { ink } else { Color32::WHITE }
}

impl Theme {
    pub fn is_dark(&self) -> bool {
        self.dark
    }

    pub fn palette(&self) -> Palette {
        let [bg0, bg1, panel, text, muted, accent, accent2] = self.base.map(hex);
        let mut p = Palette {
            dark: self.dark,
            look: self.look,
            art: [accent, accent2, panel, text],
            bg0,
            bg1,
            panel,
            raised: mix(panel, text, 0.06),
            hover: mix(panel, text, 0.12),
            border: mix(panel, text, 0.14),
            text,
            muted,
            accent,
            accent2,
            on_accent: readable_on(accent),
            danger: hex(if self.dark { 0xff4d5e } else { 0xc8203a }),
            good: hex(if self.dark { 0x4fd67c } else { 0x1f7a3d }),
            warn: hex(if self.dark { 0xffc04a } else { 0x8a5a00 }),
        };
        // Whatever the scenery does behind the glass, text on it stays readable.
        (p.muted, p.danger, p.warn) = (p.readable(p.muted), p.readable(p.danger), p.readable(p.warn));
        p
    }
}

/// Looks a theme up by name, falling back to the first one.
pub fn find(name: &str, accent: Option<[u8; 3]>) -> Palette {
    let mut p = THEMES.iter().find(|t| t.name == name).unwrap_or(&THEMES[0]).palette();
    if let Some([r, g, b]) = accent {
        p.accent = Color32::from_rgb(r, g, b);
        p.accent2 = mix(p.accent, p.text, 0.35);
        p.on_accent = readable_on(p.accent);
        (p.art[0], p.art[1]) = (p.accent, p.accent2);
    }
    p
}

/// The theme in use, with everything the user changed about it.
pub fn dressed(ui: &UiSettings) -> Palette {
    let day = ui.follow_windows && crate::system::windows_is_light();
    with_changes(if day { &ui.day_theme } else { &ui.theme }, ui)
}

/// Any theme, with everything the user changed.
pub fn with_changes(name: &str, ui: &UiSettings) -> Palette {
    let mut p = find(name, ui.accent);
    let look = &mut p.look;
    if let Some(set) = ui.icons {
        look.icons = set;
    }
    match ui.corners {
        Corners::Theme => {}
        Corners::Square => (look.corner, look.button) = (0.0, 0.0),
        Corners::Soft => (look.corner, look.button) = (8.0, 6.0),
        Corners::Round => (look.corner, look.button) = (16.0, 30.0),
    }
    look.solid = ui.solid_panels;
    look.scenery = match ui.backdrop {
        Backdrop::Full => 1.0,
        Backdrop::Subtle => 0.4,
        Backdrop::Off => 0.0,
    };
    p
}

impl Palette {
    /// Every shade a glass panel can take, given what may be behind it.
    pub fn surfaces(&self) -> Vec<Color32> {
        let mut all: Vec<_> =
            [self.bg0, self.bg1, self.accent, self.accent2].iter().map(|b| mix(*b, self.panel, GLASS)).collect();
        all.push(self.panel);
        match self.look.skin {
            // Titles sit on the window frame itself.
            Skin::Seven => all.extend([self.bg0, self.bg1].map(|b| mix(b, hex(0xd4e6f6), 0.74))),
            // Words stand in the open, and tiles darken toward the floor.
            Skin::Dash => all.extend([self.bg0, self.bg1, hex(0xd5dbd2)]),
            Skin::Neon => all.push(mix(self.panel, self.accent, 0.09)),
            Skin::Metal => all.push(mix(self.panel, Color32::WHITE, 0.1)),
            Skin::Pro => all.push(self.header()),
            _ => {}
        }
        if self.dark {
            all.push(mix(self.panel, Color32::WHITE, SHINE));
        }
        all
    }

    /// Moves a color toward the text color until it reads on every panel.
    fn readable(&self, c: Color32) -> Color32 {
        let on = self.surfaces();
        (0..=20)
            .map(|i| mix(c, self.text, i as f32 / 20.0))
            .find(|c| on.iter().all(|s| contrast(*c, *s) >= 4.5))
            .unwrap_or(self.text)
    }

    /// The accent, darkened or lightened until it reads as text on panels.
    pub fn accent_text(&self) -> Color32 {
        self.readable(self.accent)
    }

    /// The strip along the top of a panel in the Pro look.
    pub fn header(&self) -> Color32 {
        if self.dark { mix(self.panel, Color32::WHITE, 0.045) } else { mix(self.panel, self.text, 0.035) }
    }

    /// The recessed parts of controls and text fields.
    pub fn well(&self) -> Color32 {
        if self.dark { mix(self.panel, Color32::BLACK, 0.4) } else { mix(self.panel, self.accent, 0.1) }
    }

    /// Icon tile colors: full variety in some themes, leaning toward the accent elsewhere.
    pub fn hue(&self, h: Hue) -> Color32 {
        let base = hex(match h {
            Hue::Blue => 0x1b86dc,
            Hue::Green => 0x55ad22,
            Hue::Orange => 0xf07f16,
            Hue::Pink => 0xe04391,
            Hue::Purple => 0x8455cf,
            Hue::Teal => 0x11988f,
            Hue::Steel => 0x6d8a9f,
            Hue::Red => 0xd8323c,
        });
        let c = mix(base, self.art[0], self.look.tint);
        (0..=10)
            .map(|i| mix(c, Color32::BLACK, i as f32 / 10.0))
            .find(|c| contrast(Color32::WHITE, *c) >= 2.8)
            .unwrap_or(c)
    }

    /// Makes stock egui widgets match.
    pub fn apply(&self, style: &mut Style, animations: bool) {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        let round = CornerRadius::same(self.look.button.min(if self.look.skin == Skin::Seven { 2.0 } else { 8.0 }) as u8);
        v.override_text_color = Some(self.text);
        v.weak_text_color = Some(self.muted);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = self.panel;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = CornerRadius::same(self.look.corner as u8);
        v.menu_corner_radius = CornerRadius::same(self.look.corner.min(12.0) as u8);
        v.extreme_bg_color = self.well();
        v.text_edit_bg_color = Some(self.well());
        v.faint_bg_color = self.raised;
        v.hyperlink_color = self.accent_text();
        v.selection.bg_fill = fade(self.accent, 0.35);
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.slider_trailing_fill = true;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        let shadow = Shadow { offset: [0, 10], blur: 32, spread: 0, color: Color32::from_black_alpha(90) };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        for (w, fill, line) in [
            (&mut v.widgets.noninteractive, self.panel, self.border),
            (&mut v.widgets.inactive, self.raised, self.border),
            (&mut v.widgets.hovered, self.hover, mix(self.border, self.accent, 0.5)),
            (&mut v.widgets.active, self.hover, self.accent),
            (&mut v.widgets.open, self.hover, self.accent),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.5, self.text);
            w.corner_radius = round;
            w.expansion = 0.0;
        }
        // Menus and number fields follow the skin too.
        match self.look.skin {
            Skin::Seven => {
                v.window_fill = hex(0xf6f8fb);
                v.window_stroke = Stroke::new(1.0, hex(0x8b949e));
                v.menu_corner_radius = CornerRadius::same(3);
                v.window_corner_radius = CornerRadius::same(6);
                v.popup_shadow = Shadow { offset: [2, 3], blur: 8, spread: 0, color: Color32::from_black_alpha(110) };
                v.selection.bg_fill = hex(0xb5d7f8);
                v.text_edit_bg_color = Some(Color32::WHITE);
                for (w, fill, line) in [
                    (&mut v.widgets.inactive, Color32::WHITE, hex(0xabadb3)),
                    (&mut v.widgets.hovered, hex(0xeaf6fd), hex(0x5794bf)),
                    (&mut v.widgets.active, hex(0xc4e5f6), hex(0x2c628b)),
                    (&mut v.widgets.open, hex(0xc4e5f6), hex(0x2c628b)),
                ] {
                    (w.bg_fill, w.weak_bg_fill, w.bg_stroke) = (fill, fill, Stroke::new(1.0, line));
                }
            }
            Skin::Dash => {
                v.window_fill = hex(0xfbfcfa);
                v.window_stroke = Stroke::new(1.0, hex(0xa9b3a5));
                v.text_edit_bg_color = Some(hex(0xf0f3ee));
            }
            Skin::Neon => {
                v.window_fill = mix(self.panel, Color32::BLACK, 0.25);
                v.window_stroke = Stroke::new(1.2, mix(self.accent2, Color32::WHITE, 0.2));
                v.window_shadow = Shadow { offset: [0, 0], blur: 26, spread: 0, color: fade(self.accent2, 0.4) };
                v.popup_shadow = v.window_shadow;
            }
            Skin::Crt => {
                v.window_stroke = Stroke::new(1.0, self.accent);
                v.window_shadow = Shadow::NONE;
                v.popup_shadow = Shadow::NONE;
            }
            Skin::Paper => v.text_edit_bg_color = Some(mix(self.panel, self.text, 0.04)),
            Skin::Metal => v.window_stroke = Stroke::new(1.0, mix(self.accent, self.accent2, 0.4)),
            _ => {}
        }
        style.visuals = v;
        style.animation_time = if animations { 0.14 } else { 0.0 };
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size = vec2(36.0, 30.0);
        style.spacing.menu_margin = Margin::same(8);
        style.spacing.combo_width = 200.0;
        style.spacing.slider_width = 180.0;
        style.spacing.scroll.bar_width = 8.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plenty_of_themes_with_unique_names() {
        assert!(THEMES.len() >= 40);
        let mut names: Vec<_> = THEMES.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), THEMES.len());
        assert!(THEMES.iter().any(|t| t.name == crate::model::UiSettings::default().theme));
    }

    #[test]
    fn every_theme_is_readable() {
        for t in THEMES {
            let p = t.palette();
            for (what, fg) in [
                ("text", p.text),
                ("muted", p.muted),
                ("accent text", p.accent_text()),
                ("danger", p.danger),
                ("warning", p.warn),
            ] {
                for on in p.surfaces() {
                    let c = contrast(fg, on);
                    assert!(c >= 4.5, "{}: {what} is only {c:.2} on {on:?}", t.name);
                }
            }
            assert!(contrast(p.text, p.hover) >= 4.5, "{}: hover", t.name);
            assert!(contrast(p.text, p.well()) >= 4.5, "{}: field", t.name);
        }
    }

    #[test]
    fn any_custom_accent_keeps_labels_readable() {
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let p = find("Paper", Some([r as u8, g as u8, b as u8]));
                    for (_, face) in &super::super::aero::gel_stops(p.accent, p.on_accent, 1.0)[1..3] {
                        assert!(contrast(p.on_accent, *face) >= 4.3);
                    }
                    assert!(contrast(p.accent_text(), p.panel) >= 4.5);
                }
            }
        }
    }
}
