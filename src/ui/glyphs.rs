//! The small signs on buttons: line drawings on a grid from -10 to 10, with round ends and one
//! line width, so they look like one family next to each other.

use super::{
    art::Icon,
    raster::Op::{self, *},
    symbols::{self, W},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glyph {
    Settings,
    Window,
    Screen,
    Text,
    Volume,
    Folder,
    Replay,
    Keyboard,
    Live,
    Globe,
    Sliders,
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
    Trash,
    Copy,
    Fit,
    Flip,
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

#[cfg(test)]
pub const ALL: [Glyph; 44] = {
    use Glyph::*;
    [
        Settings, Window, Screen, Text, Volume, Folder, Replay, Keyboard, Live, Globe, Sliders, Add, Show, Hide, Lock, Unlock,
        Undo, Redo, Mic, MicOff, Mute, Pause, Play, Check, Close, Trash, Copy, Fit, Flip, Warning, Info, Refresh, Search, Camera,
        Flag, Split, StudioMode, Switch, Stats, Left, Up, Down, Right, Chevron,
    ]
};

const EYE: &str = "M -9 0 C -5.6 -7.2 5.6 -7.2 9 0 C 5.6 7.2 -5.6 7.2 -9 0 Z";
const SPEAKER: &str = "M -9 -3 L -5.4 -3 L -0.6 -7.2 L -0.6 7.2 L -5.4 3 L -9 3 Z";
const CUP: &str = "M -6.4 -0.8 C -6.4 7 6.4 7 6.4 -0.8";

/// The line drawing.
pub fn line(g: Glyph) -> Vec<Op> {
    use Op::Line as L;
    let main = |icon| {
        let a = symbols::art(icon);
        [a.frame, a.detail].concat()
    };
    let own: &[Op] = match g {
        Glyph::Settings => return main(Icon::Settings),
        Glyph::Window => return main(Icon::Window),
        Glyph::Screen => return main(Icon::Screen),
        Glyph::Text => return main(Icon::Text),
        Glyph::Volume => return main(Icon::Sound),
        Glyph::Folder => return main(Icon::Files),
        Glyph::Replay => return main(Icon::Replay),
        Glyph::Keyboard => return main(Icon::Keys),
        Glyph::Live => return main(Icon::Live),
        Glyph::Globe => return main(Icon::Globe),
        Glyph::Sliders => return main(Icon::Sliders),
        Glyph::Add => &[L("M -7 0 L 7 0", W), L("M 0 -7 L 0 7", W)],
        Glyph::Show => &[L(EYE, W), L("O 0 0 2.6", W)],
        Glyph::Hide => &[L(EYE, W), L("O 0 0 2.6", W), CutLine("M -5.4 -8.6 L 9 5.8", 2.0), L("M -7.4 -7.4 L 7.4 7.4", W)],
        Glyph::Lock => &[L("R -6.6 -1.2 6.6 8.4 2", W), L("M -3.9 -1.2 L -3.9 -4.4 C -3.9 -9.8 3.9 -9.8 3.9 -4.4 L 3.9 -1.2", W)],
        Glyph::Unlock => &[L("R -6.6 -1.2 6.6 8.4 2", W), L("M -3.9 -1.2 L -3.9 -4.4 C -3.9 -9.4 2.8 -10 3.7 -5.8", W)],
        Glyph::Undo => &[L("M -3.6 -7.8 L -8 -3.4 L -3.6 1", W), L("M -8 -3.4 L 2.8 -3.4 C 10 -3.4 10 7 2.8 7 L -1.6 7", W)],
        Glyph::Redo => &[L("M 3.6 -7.8 L 8 -3.4 L 3.6 1", W), L("M 8 -3.4 L -2.8 -3.4 C -10 -3.4 -10 7 -2.8 7 L 1.6 7", W)],
        Glyph::Mic => &[L("R -3.1 -9 3.1 2 3.1", W), L(CUP, W), L("M 0 5.2 L 0 8.8", W)],
        Glyph::MicOff => &[L("R -3.1 -9 3.1 2 3.1", W), L(CUP, W), L("M 0 5.2 L 0 8.8", W), CutLine("M -6 -8.6 L 9 6.4", 2.0), L("M -8 -7.4 L 7.6 8.2", W)],
        Glyph::Mute => &[L(SPEAKER, W), L("M 3.8 -2.8 L 9 2.8", W), L("M 9 -2.8 L 3.8 2.8", W)],
        Glyph::Pause => &[Add("R -5.8 -7.2 -1.9 7.2 1.3"), Add("R 1.9 -7.2 5.8 7.2 1.3")],
        Glyph::Play => &[Add("M -4.8 -7 C -4.8 -8.2 -3.7 -8.8 -2.7 -8.2 L 7.4 -1.3 C 8.4 -0.6 8.4 0.6 7.4 1.3 L -2.7 8.2 C -3.7 8.8 -4.8 8.2 -4.8 7 Z")],
        Glyph::Check => &[L("M -7.4 0.4 L -2.6 5.4 L 7.6 -5.4", 2.1)],
        Glyph::Close => &[L("M -5.8 -5.8 L 5.8 5.8", W), L("M 5.8 -5.8 L -5.8 5.8", W)],
        Glyph::Trash => &[
            L("M -8 -5 L 8 -5", W), L("M -3 -5 L -3 -8.4 L 3 -8.4 L 3 -5", W),
            L("M -6.2 -5 L -5.5 6.8 C -5.4 7.9 -4.8 8.6 -3.7 8.6 L 3.7 8.6 C 4.8 8.6 5.4 7.9 5.5 6.8 L 6.2 -5", W),
            L("M -1.9 -1.2 L -1.9 4.6", 1.4), L("M 1.9 -1.2 L 1.9 4.6", 1.4),
        ],
        Glyph::Copy => &[L("R -3.6 -3.6 8.4 8.4 2", W), L("M -7 3.6 C -7.9 3.4 -8.4 2.8 -8.4 1.8 L -8.4 -6.4 C -8.4 -7.6 -7.6 -8.4 -6.4 -8.4 L 1.8 -8.4 C 2.8 -8.4 3.4 -7.9 3.6 -7", W)],
        Glyph::Fit => &[
            L("M -8.2 -3.4 L -8.2 -8.2 L -3.4 -8.2", W), L("M 3.4 -8.2 L 8.2 -8.2 L 8.2 -3.4", W),
            L("M 8.2 3.4 L 8.2 8.2 L 3.4 8.2", W), L("M -3.4 8.2 L -8.2 8.2 L -8.2 3.4", W),
        ],
        Glyph::Flip => &[L("M -3 -7 L -3 7 L -9 7 Z", W), Add("M 3 -7 L 9 7 L 3 7 Z"), L("M 3 -7 L 3 7 L 9 7 Z", W), L("M 0 -8.8 L 0 8.8", 1.2)],
        Glyph::Warning => &[L("M -1.4 -7.6 C -0.8 -8.7 0.8 -8.7 1.4 -7.6 L 8.6 5.4 C 9.3 6.6 8.5 7.8 7.2 7.8 L -7.2 7.8 C -8.5 7.8 -9.3 6.6 -8.6 5.4 Z", W), L("M 0 -3 L 0 1.4", W), Add("O 0 4.6 1.1")],
        Glyph::Info => &[L("O 0 0 8.8", W), Add("O 0 -4 1.15"), L("M 0 -0.4 L 0 4.4", W)],
        Glyph::Refresh => &[L("A 0 0 7.8 0 317", W), L("M 5.7 -5.3 L 7.6 -3.4", W), L("M 7.8 -7.8 L 7.8 -3.2 L 3.2 -3.2", W)],
        Glyph::Search => &[L("O -1.6 -1.6 6.4", W), L("M 3.2 3.2 L 8.4 8.4", W)],
        Glyph::Camera => &[
            L("M -9 4.8 L -9 -3 C -9 -4.2 -8.2 -5 -7 -5 L -5.2 -5 L -3.8 -7.2 C -3.5 -7.7 -3 -8 -2.4 -8 L 2.4 -8 C 3 -8 3.5 -7.7 3.8 -7.2 L 5.2 -5 L 7 -5 C 8.2 -5 9 -4.2 9 -3 L 9 4.8 C 9 6 8.2 6.8 7 6.8 L -7 6.8 C -8.2 6.8 -9 6 -9 4.8 Z", W),
            L("O 0 0.6 3.4", W),
        ],
        Glyph::Flag => &[L("M -6 -8.6 L -6 8.8", W), L("M -6 -7.6 C -2 -9.6 2 -5.6 7.4 -7.6 L 7.4 1.4 C 2 3.4 -2 -0.6 -6 1.4", W)],
        Glyph::Split => &[
            L("M -3.4 -7 L -6.6 -7 C -7.9 -7 -8.8 -6.1 -8.8 -4.8 L -8.8 4.8 C -8.8 6.1 -7.9 7 -6.6 7 L -3.4 7", W),
            L("M 3.4 -7 L 6.6 -7 C 7.9 -7 8.8 -6.1 8.8 -4.8 L 8.8 4.8 C 8.8 6.1 7.9 7 6.6 7 L 3.4 7", W),
            L("M 0 -8.8 L 0 8.8", W),
        ],
        Glyph::StudioMode => &[L("R -9 -6.6 -1.4 6.6 2", W), Add("R 0.6 -7.4 9.8 7.4 2.6")],
        Glyph::Switch => &[L("M -8 -3.8 L 7.8 -3.8", W), L("M 4.2 -7.4 L 7.8 -3.8 L 4.2 -0.2", W), L("M 8 3.8 L -7.8 3.8", W), L("M -4.2 0.2 L -7.8 3.8 L -4.2 7.4", W)],
        Glyph::Stats => &[L("M -7 7.6 L -7 1.6", 2.4), L("M -2.3 7.6 L -2.3 -3", 2.4), L("M 2.3 7.6 L 2.3 -0.6", 2.4), L("M 7 7.6 L 7 -7.6", 2.4)],
        Glyph::Left => &[L("M 7.6 0 L -7.2 0", W), L("M -1.8 -5.6 L -7.4 0 L -1.8 5.6", W)],
        Glyph::Right => &[L("M -7.6 0 L 7.2 0", W), L("M 1.8 -5.6 L 7.4 0 L 1.8 5.6", W)],
        Glyph::Up => &[L("M 0 7.6 L 0 -7.2", W), L("M -5.6 -1.8 L 0 -7.4 L 5.6 -1.8", W)],
        Glyph::Down => &[L("M 0 -7.6 L 0 7.2", W), L("M -5.6 1.8 L 0 7.4 L 5.6 1.8", W)],
        Glyph::Chevron => &[L("M -6.6 -3.3 L 0 3.4 L 6.6 -3.3", 2.1)],
    };
    own.to_vec()
}
