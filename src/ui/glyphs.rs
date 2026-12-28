//! The small signs on buttons, on a grid from -10 to 10: line drawings, and full-color ones for
//! themes from the days when toolbars had color.

use super::{
    raster::Op,
    symbols::Layer::{self, *},
};
use Op::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glyph {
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
    Volume,
    Folder,
    Replay,
    Keyboard,
    Access,
    Live,
    Globe,
    Add,
    Show,
    Hide,
    Lock,
    Unlock,
    Undo,
    Redo,
    Mic,
    MicOff,
    Mute,
    Pause,
    Play,
    Check,
    Close,
    Warning,
    Info,
    Refresh,
    Search,
    Camera,
    Flag,
    Split,
    StudioMode,
    Switch,
    Stats,
    Left,
    Up,
    Down,
    Right,
    Chevron,
}

/// The signs that share a subject with a main icon.
pub const ALL_MAIN: [Glyph; 17] = {
    use Glyph::*;
    [
        Studio, Themes, Settings, Game, Window, Screen, Webcam, Image, Text, Color, Volume, Folder, Replay, Keyboard, Access,
        Live, Globe,
    ]
};

#[cfg(test)]
pub const ALL: [Glyph; 46] = {
    use Glyph::*;
    [
        Studio, Themes, Settings, Game, Window, Screen, Webcam, Image, Text, Color, Volume, Folder, Replay, Keyboard, Access,
        Live, Globe, Add, Show, Hide, Lock, Unlock, Undo, Redo, Mic, MicOff, Mute, Pause, Play, Check, Close, Warning, Info,
        Refresh, Search, Camera, Flag, Split, StudioMode, Switch, Stats, Left, Up, Down, Right, Chevron,
    ]
};

/// Line width that suits a 15-point sign.
const W: f32 = 1.7;

/// The line drawing.
pub fn line(g: Glyph) -> &'static [Op] {
    use Op::Line as L;
    match g {
        Glyph::Studio => &[L("R -8.8 -5.6 3.8 5.6 2", W), L("M 3.8 -1.6 L 8.8 -4.6 L 8.8 4.6 L 3.8 1.6", W)],
        Glyph::Themes => &[
            L("M 0.4 -8 C 5.6 -8 9 -4.6 9 -0.8 C 9 2.4 6.6 3 4.8 2.8 C 2.6 2.6 1.8 4 2.5 5.6 C 3.2 7.2 1.8 8.2 0 8.2 C -5.4 8.2 -9 4.8 -9 0.2 C -9 -4.6 -5 -8 0.4 -8 Z", W),
            Add("O -5 1.2 1.3"),
            Add("O -3.4 -3.4 1.3"),
            Add("O 1.2 -4.6 1.3"),
            Add("O 5.2 -1.8 1.3"),
        ],
        Glyph::Settings => &[L("G 0 0 8.8 2.2 8", W), L("O 0 0 2.8", W)],
        Glyph::Game => &[
            L("M -5.4 -5 C -3.4 -5.4 -3 -4.2 -1.6 -4.2 L 1.6 -4.2 C 3 -4.2 3.4 -5.4 5.4 -5 C 7.8 -4.2 9.4 2 9 4.8 C 8.6 6.8 6.6 6.4 5.4 4.4 C 4.4 2.8 3.6 2.2 2.4 2.2 L -2.4 2.2 C -3.6 2.2 -4.4 2.8 -5.4 4.4 C -6.6 6.4 -8.6 6.8 -9 4.8 C -9.4 2 -7.8 -4.2 -5.4 -5 Z", W),
            L("M -6 -1 L -3 -1", 1.4),
            L("M -4.5 -2.5 L -4.5 0.5", 1.4),
            Add("O 3.6 -0.2 1.1"),
            Add("O 5.8 -2 1.1"),
        ],
        Glyph::Window => &[L("R -8.8 -7.2 8.8 7.2 1.8", W), L("M -8.8 -3 L 8.8 -3", W)],
        Glyph::Screen => &[L("R -8.8 -7.4 8.8 4 1.6", W), L("M 0 4 L 0 7.8", W), L("M -4.4 7.8 L 4.4 7.8", W)],
        Glyph::Webcam => &[L("O 0 -1.8 6.8", W), L("O 0 -1.8 2.6", W), L("M -4.6 8.6 L 4.6 8.6", W), L("M 0 5 L 0 8.6", W)],
        Glyph::Image => &[
            L("R -8.8 -7.2 8.8 7.2 1.8", W),
            L("M -8.4 4.4 L -3.4 -0.8 L 1 3.8 L 3.6 1.6 L 8.4 5.6", W),
            Add("O 3.8 -3 1.6"),
        ],
        Glyph::Text => &[L("M -6.8 8 L 0 -8 L 6.8 8", W), L("M -4.4 2.8 L 4.4 2.8", W)],
        Glyph::Color => &[
            L("M 0 -8.6 C 1.6 -5.2 6 -1.4 6 2.8 C 6 6.2 3.4 8.4 0 8.4 C -3.4 8.4 -6 6.2 -6 2.8 C -6 -1.4 -1.6 -5.2 0 -8.6 Z", W),
            L("A 0 2.6 2.9 100 170", 1.4),
        ],
        Glyph::Volume => &[
            L("M -8.8 -2.8 L -5.2 -2.8 L -0.6 -7 L -0.6 7 L -5.2 2.8 L -8.8 2.8 Z", W),
            L("A 0 0 4.4 -45 45", W),
            L("A 0 0 8.4 -45 45", W),
        ],
        Glyph::Folder => &[L("M -8.8 6.6 L -8.8 -6.6 L -2.6 -6.6 L -0.4 -4 L 8.8 -4 L 8.8 6.6 Z", W), L("M -8.8 -0.6 L 8.8 -0.6", 1.4)],
        Glyph::Replay => &[
            L("A 0.4 0.4 7.4 -150 160", W),
            L("M -8.4 -7.4 L -6.4 -2.9 L -1.6 -4.2", W),
            L("M 0.4 -3.6 L 0.4 0.8 L 3.6 2.6", W),
        ],
        Glyph::Keyboard => &[
            L("R -9 -5.6 9 5.6 1.8", W),
            Add("O -5.4 -1.8 1"),
            Add("O -1.8 -1.8 1"),
            Add("O 1.8 -1.8 1"),
            Add("O 5.4 -1.8 1"),
            L("M -4 2.2 L 4 2.2", 1.6),
        ],
        Glyph::Access => &[
            L("O 0 0 8.8", W),
            Add("O 0 -4.8 1.5"),
            L("M -4.8 -1.8 L 4.8 -1.8", 1.5),
            L("M 0 -1.8 L 0 1.6 L -2.4 5.4", 1.5),
            L("M 0 1.6 L 2.4 5.4", 1.5),
        ],
        Glyph::Live => &[
            Add("O 0 0 2.1"),
            L("A 0 0 5.2 -48 48", W),
            L("A 0 0 8.8 -48 48", W),
            L("A 0 0 5.2 132 228", W),
            L("A 0 0 8.8 132 228", W),
        ],
        Glyph::Globe => &[
            L("O 0 0 8.6", W),
            L("M -8.6 0 L 8.6 0", 1.4),
            L("M 0 -8.6 C -5 -4 -5 4 0 8.6", 1.4),
            L("M 0 -8.6 C 5 -4 5 4 0 8.6", 1.4),
        ],
        Glyph::Add => &[L("M -7.4 0 L 7.4 0", 1.9), L("M 0 -7.4 L 0 7.4", 1.9)],
        Glyph::Show => &[L("M -9 0 C -5.4 -7.4 5.4 -7.4 9 0 C 5.4 7.4 -5.4 7.4 -9 0 Z", W), L("O 0 0 2.6", W)],
        Glyph::Hide => &[
            L("M -9 0 C -5.4 -7.4 5.4 -7.4 9 0 C 5.4 7.4 -5.4 7.4 -9 0 Z", W),
            L("O 0 0 2.6", W),
            CutLine("M -5 -8.8 L 9 7.4", 1.8),
            L("M -7 -7.8 L 7 7.8", W),
        ],
        Glyph::Lock => &[L("R -6.4 -1.2 6.4 8.2 1.6", W), L("M -3.8 -1.2 L -3.8 -4.4 C -3.8 -9.6 3.8 -9.6 3.8 -4.4 L 3.8 -1.2", W), Add("O 0 3.4 1.5")],
        Glyph::Unlock => &[L("R -6.4 -1.2 6.4 8.2 1.6", W), L("M -3.8 -1.2 L -3.8 -4.8 C -3.8 -9.6 2.6 -10 3.8 -5.8", W), Add("O 0 3.4 1.5")],
        Glyph::Undo => &[L("M -3.4 -7.6 L -8 -3 L -3.4 1.6", W), L("M -8 -3 L 2.6 -3 C 9.6 -3 9.6 7 2.6 7 L -2.4 7", W)],
        Glyph::Redo => &[L("M 3.4 -7.6 L 8 -3 L 3.4 1.6", W), L("M 8 -3 L -2.6 -3 C -9.6 -3 -9.6 7 -2.6 7 L 2.4 7", W)],
        Glyph::Mic => &[
            L("R -3 -9 3 1.8 3", W),
            L("M -6.2 -1 C -6.2 7.2 6.2 7.2 6.2 -1", W),
            L("M 0 5.2 L 0 8.8", W),
            L("M -3 8.8 L 3 8.8", W),
        ],
        Glyph::MicOff => &[
            L("R -3 -9 3 1.8 3", W),
            L("M -6.2 -1 C -6.2 7.2 6.2 7.2 6.2 -1", W),
            L("M 0 5.2 L 0 8.8", W),
            L("M -3 8.8 L 3 8.8", W),
            CutLine("M -6 -8.8 L 9 7.2", 1.8),
            L("M -8 -7.8 L 7.4 8", W),
        ],
        Glyph::Mute => &[
            L("M -8.8 -2.8 L -5.2 -2.8 L -0.6 -7 L -0.6 7 L -5.2 2.8 L -8.8 2.8 Z", W),
            L("M 3.4 -3 L 9 3", W),
            L("M 9 -3 L 3.4 3", W),
        ],
        Glyph::Pause => &[Add("R -6 -7.4 -1.8 7.4 1.1"), Add("R 1.8 -7.4 6 7.4 1.1")],
        Glyph::Play => &[Add("M -5 -7.4 C -5 -8.4 -4 -8.8 -3.2 -8.2 L 7.2 -1.2 C 8.2 -0.6 8.2 0.6 7.2 1.2 L -3.2 8.2 C -4 8.8 -5 8.4 -5 7.4 Z")],
        Glyph::Check => &[L("M -7.6 0.4 L -2.6 5.6 L 7.8 -5.6", 2.3)],
        Glyph::Close => &[L("M -6.4 -6.4 L 6.4 6.4", 1.9), L("M 6.4 -6.4 L -6.4 6.4", 1.9)],
        Glyph::Warning => &[L("M 0 -8 L 8.8 7.6 L -8.8 7.6 Z", W), L("M 0 -2.8 L 0 2.4", 1.8), Add("O 0 5 1.15")],
        Glyph::Info => &[L("O 0 0 8.6", W), Add("O 0 -4 1.2"), L("M 0 -0.6 L 0 4.6", 1.8)],
        Glyph::Refresh => &[L("A 0 0 7.2 -60 200", W), L("M 9 -8.4 L 3.4 -6.4 L 5.4 -1", W)],
        Glyph::Search => &[L("O -1.8 -1.8 6", 1.9), L("M 2.8 2.8 L 8.2 8.2", 2.4)],
        Glyph::Camera => &[
            L("M -8.8 -4.6 L -4.8 -4.6 L -3 -7.4 L 3 -7.4 L 4.8 -4.6 L 8.8 -4.6 L 8.8 7 L -8.8 7 Z", W),
            L("O 0 1 3.5", W),
        ],
        Glyph::Flag => &[L("M -5.6 -8.4 L -5.6 8.8", W), L("M -5.6 -7.8 C -1.4 -10 1.4 -5.4 6.8 -7.6 L 6.8 1 C 1.4 3.2 -1.4 -1.4 -5.6 0.8", W)],
        Glyph::Split => &[
            L("M -3 -7.6 L -8.6 -7.6 L -8.6 7.6 L -3 7.6", W),
            L("M 3 -7.6 L 8.6 -7.6 L 8.6 7.6 L 3 7.6", W),
            L("M 0 -8.6 L 0 -4.6", W),
            L("M 0 -2 L 0 2", W),
            L("M 0 4.6 L 0 8.6", W),
        ],
        Glyph::StudioMode => &[L("R -9 -6 -1.2 6 1.3", W), Add("R 1 -6.8 9.6 6.8 1.6")],
        Glyph::Switch => &[
            L("M -8 -3.8 L 7.6 -3.8", W),
            L("M 4 -7.8 L 8 -3.8 L 4 0.2", W),
            L("M 8 4.2 L -7.6 4.2", W),
            L("M -4 0.2 L -8 4.2 L -4 8.2", W),
        ],
        Glyph::Stats => &[L("M -8.6 -8.2 L -8.6 8 L 8.8 8", W), L("M -5.2 3.8 L -1.6 -1.6 L 2 1.6 L 7.6 -5.6", W)],
        Glyph::Left => &[L("M 8 0 L -7.6 0", W), L("M -2 -5.8 L -7.8 0 L -2 5.8", W)],
        Glyph::Right => &[L("M -8 0 L 7.6 0", W), L("M 2 -5.8 L 7.8 0 L 2 5.8", W)],
        Glyph::Up => &[L("M 0 8 L 0 -7.6", W), L("M -5.8 -2 L 0 -7.8 L 5.8 -2", W)],
        Glyph::Down => &[L("M 0 -8 L 0 7.6", W), L("M -5.8 2 L 0 7.8 L 5.8 2", W)],
        Glyph::Chevron => &[L("M -6.4 -3 L 0 3.4 L 6.4 -3", 2.1)],
    }
}

const EYE: &str = "M -9.6 0 C -5.6 -7.6 5.6 -7.6 9.6 0 C 5.6 7.6 -5.6 7.6 -9.6 0 Z";
const SHACKLE: &str = "M -4 -2.2 L -4 -5 C -4 -9.4 4 -9.4 4 -5 L 4 -2.2";

/// The full-color drawing. Signs that share a picture with a main icon have none of their own.
pub fn color(g: Glyph) -> Option<&'static [Layer]> {
    Some(match g {
        Glyph::Add => &[Body("M -2.4 -8.4 L 2.4 -8.4 L 2.4 -2.4 L 8.4 -2.4 L 8.4 2.4 L 2.4 2.4 L 2.4 8.4 L -2.4 8.4 L -2.4 2.4 L -8.4 2.4 L -8.4 -2.4 L -2.4 -2.4 Z", 0xa6e463, 0x2f8f18)],
        Glyph::Show => &[
            Body(EYE, 0xffffff, 0xd3dee8),
            Body("O 0 0 4.1", 0x7cc8fb, 0x1552a4),
            Flat("O 0 0 1.9", 0x0c1c30, 0x14304f),
            Flat("O -1.3 -1.4 1", 0xffffff, 0xffffff),
        ],
        Glyph::Hide => &[
            Body(EYE, 0xf4f6f8, 0xbcc7d1),
            Body("O 0 0 4.1", 0xb4c0ca, 0x6d7b88),
            Flat("O 0 0 1.9", 0x3c4752, 0x4c5863),
            Rod("M -7 -7.4 L 7 7.4", 2.0, 0xff8a78, 0xc0121e),
        ],
        Glyph::Lock => &[
            Rod(SHACKLE, 2.6, 0xf4f8fb, 0x7f8e9b),
            Body("R -7 -2.6 7 9 1.3", 0xffe58a, 0xd88f0c),
            Shine("R -6.2 -1.8 6.2 1.8 0.8", 60, 10),
            Flat("M -1.5 3 C -1.5 0.8 1.5 0.8 1.5 3 C 1.5 3.8 1 4.2 0.8 4.4 L 1.2 6.8 L -1.2 6.8 L -0.8 4.4 C -1 4.2 -1.5 3.8 -1.5 3 Z", 0x6b4508, 0x4a2f04),
        ],
        Glyph::Unlock => &[
            Rod("M -4 -2.2 L -4 -5.4 C -4 -9.6 3 -10 4 -6", 2.6, 0xf4f8fb, 0x7f8e9b),
            Body("R -7 -2.6 7 9 1.3", 0xeef3f7, 0x9dabb8),
            Shine("R -6.2 -1.8 6.2 1.8 0.8", 70, 10),
            Flat("M -1.5 3 C -1.5 0.8 1.5 0.8 1.5 3 C 1.5 3.8 1 4.2 0.8 4.4 L 1.2 6.8 L -1.2 6.8 L -0.8 4.4 C -1 4.2 -1.5 3.8 -1.5 3 Z", 0x55626e, 0x3a444d),
        ],
        Glyph::Undo => &[Body("M -9 -2.4 L -2.8 -8.6 L -2.8 -5 L 2 -5 C 11.4 -5 11 8.4 1 8.4 L -3 8.4 L -3 4.8 L 1 4.8 C 6 4.8 6 0.2 2 0.2 L -2.8 0.2 L -2.8 3.8 Z", 0x8fd0fb, 0x1558b0)],
        Glyph::Redo => &[Body("M 9 -2.4 L 2.8 -8.6 L 2.8 -5 L -2 -5 C -11.4 -5 -11 8.4 -1 8.4 L 3 8.4 L 3 4.8 L -1 4.8 C -6 4.8 -6 0.2 -2 0.2 L 2.8 0.2 L 2.8 3.8 Z", 0x8fd0fb, 0x1558b0)],
        Glyph::Mic => &[
            Rod("M -6 -1 C -6 7 6 7 6 -1", 1.5, 0x9aa9b6, 0x5a6874),
            Rod("M 0 5 L 0 8.4", 1.5, 0x9aa9b6, 0x5a6874),
            Rod("M -3.4 8.8 L 3.4 8.8", 1.5, 0xb4c1cc, 0x5a6874),
            Body("R -3.6 -9.4 3.6 2.4 3.6", 0xffffff, 0x8494a2),
            Wire("M -2.4 -5.6 L 2.4 -5.6", 0.7, 0x71808d),
            Wire("M -2.4 -3.4 L 2.4 -3.4", 0.7, 0x71808d),
            Wire("M -2.4 -1.2 L 2.4 -1.2", 0.7, 0x71808d),
        ],
        Glyph::MicOff => &[
            Rod("M -6 -1 C -6 7 6 7 6 -1", 1.5, 0x9aa9b6, 0x5a6874),
            Rod("M 0 5 L 0 8.4", 1.5, 0x9aa9b6, 0x5a6874),
            Body("R -3.6 -9.4 3.6 2.4 3.6", 0xffffff, 0x8494a2),
            Body("O 5 5 4.6", 0xff8f7c, 0xb80e1a),
            Wire("M 3.2 3.2 L 6.8 6.8", 1.4, 0xffffff),
            Wire("M 6.8 3.2 L 3.2 6.8", 1.4, 0xffffff),
        ],
        Glyph::Mute => &[
            Body("R -9.6 -3.2 -4.8 3.2 0.8", 0x9aa8b5, 0x4a5762),
            Body("M -6 -3 L -0.8 -7.8 C -0.2 -8.4 0.8 -8 0.8 -7 L 0.8 7 C 0.8 8 -0.2 8.4 -0.8 7.8 L -6 3 Z", 0xf7fafc, 0x83929f),
            Body("O 5 3.6 4.7", 0xff8f7c, 0xb80e1a),
            Wire("M 3.2 1.8 L 6.8 5.4", 1.4, 0xffffff),
            Wire("M 6.8 1.8 L 3.2 5.4", 1.4, 0xffffff),
        ],
        Glyph::Pause => &[Body("R -6.8 -7.8 -1.6 7.8 0.9", 0x8fd0fb, 0x1558b0), Body("R 1.6 -7.8 6.8 7.8 0.9", 0x8fd0fb, 0x1558b0)],
        Glyph::Play => &[Body("M -5.6 -8.6 L 8.6 0 L -5.6 8.6 Z", 0xa6e463, 0x2f8f18)],
        Glyph::Check => &[Body("M -8.8 0.8 L -5.8 -2.4 L -2.4 1.4 L 6 -7.8 L 9 -5 L -2.4 7.8 Z", 0xa6e463, 0x2a8614)],
        Glyph::Close => &[Body("M -8 -5 L -5 -8 L 0 -3 L 5 -8 L 8 -5 L 3 0 L 8 5 L 5 8 L 0 3 L -5 8 L -8 5 L -3 0 Z", 0xff9a86, 0xb80e1a)],
        Glyph::Warning => &[
            Body("M -0.9 -8.2 C -0.4 -9 0.4 -9 0.9 -8.2 L 9.4 7 C 9.8 7.8 9.4 8.6 8.4 8.6 L -8.4 8.6 C -9.4 8.6 -9.8 7.8 -9.4 7 Z", 0xfff08a, 0xf0a408),
            Wire("M 0 -3 L 0 2.6", 2.1, 0x2c2410),
            Flat("O 0 5.7 1.3", 0x2c2410, 0x2c2410),
        ],
        Glyph::Info => &[
            Body("O 0 0 9.4", 0x86ccfb, 0x1250a6),
            Shine("M -7.8 -1.4 C -7 -9.8 7 -9.8 7.8 -1.4 C 4 -3 -4 -3 -7.8 -1.4 Z", 55, 12),
            Flat("O 0 -4.6 1.5", 0xffffff, 0xffffff),
            Wire("M 0 -0.8 L 0 5.2", 2.3, 0xffffff),
        ],
        Glyph::Refresh => &[
            Body("M -8.6 -0.6 C -8.6 -8.4 1 -11 5.4 -5.8 L 7.8 -8.2 L 8.4 -0.8 L 1 -1.4 L 3.2 -3.6 C 0.4 -6.6 -4.8 -5 -5.2 -0.6 Z", 0xa6e463, 0x2f8f18),
            Body("M 8.6 0.6 C 8.6 8.4 -1 11 -5.4 5.8 L -7.8 8.2 L -8.4 0.8 L -1 1.4 L -3.2 3.6 C -0.4 6.6 4.8 5 5.2 0.6 Z", 0x8fd0fb, 0x1558b0),
        ],
        Glyph::Search => &[
            Rod("M 2.8 2.8 L 8 8", 3.0, 0x9fadb9, 0x4c5965),
            Body("O -2 -2 7", 0xfafcfe, 0x8796a4),
            Body("O -2 -2 5.1", 0xcdebff, 0x73b9ec),
            Shine("O -3.2 -3.8 2.4", 90, 20),
        ],
        Glyph::Camera => &[
            Body("M -9.4 -4.4 C -9.4 -5.2 -8.8 -5.6 -8.2 -5.6 L -4.4 -5.6 L -3 -8 L 3 -8 L 4.4 -5.6 L 8.2 -5.6 C 8.8 -5.6 9.4 -5.2 9.4 -4.4 L 9.4 6.4 C 9.4 7.2 8.8 7.6 8.2 7.6 L -8.2 7.6 C -8.8 7.6 -9.4 7.2 -9.4 6.4 Z", 0xe9eff4, 0x7d8c99),
            Flat("R -9 -0.6 9 4 0.2", 0x3d4852, 0x242c33),
            Body("O 0 1 5", 0xf7fafc, 0x97a5b1),
            Body("O 0 1 3.5", 0x5aa9ee, 0x0c2546),
            Shine("O -1 -0.2 1.2", 95, 40),
            Flat("O 7 -3.4 0.8", 0xfff2a0, 0xffc62a),
        ],
        Glyph::Flag => &[
            Body("M -4.6 -8 C -0.6 -10 2 -5.4 8.4 -7.8 L 8.4 1.4 C 2 3.8 -0.6 -0.8 -4.6 1.2 Z", 0xff9684, 0xb80e1a),
            Rod("M -5.4 -8.4 L -5.4 9", 1.7, 0xf0f4f7, 0x7c8b98),
        ],
        Glyph::Split => &[
            Body("R -9.4 -7.4 -1.8 7.4 0.8", 0xffffff, 0xc2d3e2),
            Body("R 1.8 -7.4 9.4 7.4 0.8", 0x9bd2fb, 0x2a78c8),
            Wire("M 0 -9 L 0 9", 1.1, 0xc81420),
        ],
        Glyph::StudioMode => &[
            Body("R -9.6 -6.6 -0.8 6.6 0.8", 0xf4f8fb, 0x9aaab8),
            Flat("R -8.2 -5.2 -2.2 5.2 0.2", 0x9fb0be, 0xd3dee7),
            Body("R 0.8 -6.6 9.6 6.6 0.8", 0x5c6974, 0x161c21),
            Flat("R 2.2 -5.2 8.2 5.2 0.2", 0x1d69bd, 0x6fd0fb),
        ],
        Glyph::Switch => &[
            Body("M -8.8 -5.8 L 2.6 -5.8 L 2.6 -9 L 9 -4 L 2.6 1 L 2.6 -2.2 L -8.8 -2.2 Z", 0xa6e463, 0x2f8f18),
            Body("M 8.8 5.8 L -2.6 5.8 L -2.6 9 L -9 4 L -2.6 -1 L -2.6 2.2 L 8.8 2.2 Z", 0x8fd0fb, 0x1558b0),
        ],
        Glyph::Stats => &[
            Body("R -9.2 -8.4 9.2 8.4 1.2", 0xffffff, 0xd9e4ee),
            Body("R -6.6 0.4 -3.2 6.4 0.3", 0x8fd0fb, 0x1558b0),
            Body("R -1.7 -3 1.7 6.4 0.3", 0xa6e463, 0x2f8f18),
            Body("R 3.2 -6 6.6 6.4 0.3", 0xffb27a, 0xd8480c),
        ],
        Glyph::Left => &[Body("M -9 0 L -1 -7.4 L -1 -3 L 8.4 -3 L 8.4 3 L -1 3 L -1 7.4 Z", 0x8fd0fb, 0x1558b0)],
        Glyph::Right => &[Body("M 9 0 L 1 -7.4 L 1 -3 L -8.4 -3 L -8.4 3 L 1 3 L 1 7.4 Z", 0x8fd0fb, 0x1558b0)],
        Glyph::Up => &[Body("M 0 -9 L 7.4 -1 L 3 -1 L 3 8.4 L -3 8.4 L -3 -1 L -7.4 -1 Z", 0x8fd0fb, 0x1558b0)],
        Glyph::Down => &[Body("M 0 9 L 7.4 1 L 3 1 L 3 -8.4 L -3 -8.4 L -3 1 L -7.4 1 Z", 0x8fd0fb, 0x1558b0)],
        _ => return None,
    })
}

/// The main icon whose full-color drawing a sign shares.
pub fn twin(g: Glyph) -> Option<super::art::Icon> {
    use super::art::Icon;
    Some(match g {
        Glyph::Studio => Icon::Studio,
        Glyph::Themes => Icon::Themes,
        Glyph::Settings => Icon::Settings,
        Glyph::Game => Icon::Game,
        Glyph::Window => Icon::Window,
        Glyph::Screen => Icon::Screen,
        Glyph::Webcam => Icon::Webcam,
        Glyph::Image => Icon::Image,
        Glyph::Text => Icon::Text,
        Glyph::Color => Icon::Color,
        Glyph::Volume => Icon::Sound,
        Glyph::Folder => Icon::Files,
        Glyph::Replay => Icon::Replay,
        Glyph::Keyboard => Icon::Keys,
        Glyph::Access => Icon::Access,
        Glyph::Live => Icon::Live,
        Glyph::Globe => Icon::Globe,
        _ => return None,
    })
}
