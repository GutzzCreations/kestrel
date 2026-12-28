//! The artwork of the main icons, on a grid from -10 to 10: a one-color symbol that themes carve,
//! emboss or light up, and a full-color drawing in the manner of the Windows 7 era.

use super::{art::Icon, raster::Op};
use Op::*;

/// One layer of a full-color drawing.
pub enum Layer {
    /// A solid thing: gradient from top to bottom, dark outline, lit inner rim.
    Body(&'static str, u32, u32),
    /// The same along a line of some width.
    Rod(&'static str, f32, u32, u32),
    /// A gradient without outline.
    Flat(&'static str, u32, u32),
    /// A plain line.
    Wire(&'static str, f32, u32),
    /// White that fades from one strength to another, in percent.
    Shine(&'static str, u8, u8),
}
use Layer::*;

const PAD: &str = "M -5.6 -5.4 C -3.6 -6 -3 -4.6 -1.6 -4.6 L 1.6 -4.6 C 3 -4.6 3.6 -6 5.6 -5.4 C 8.4 -4.4 10.2 2.4 9.8 5.4 C 9.4 7.8 6.8 7.4 5.4 5 C 4.4 3.4 3.8 2.8 2.4 2.8 L -2.4 2.8 C -3.8 2.8 -4.4 3.4 -5.4 5 C -6.8 7.4 -9.4 7.8 -9.8 5.4 C -10.2 2.4 -8.4 -4.4 -5.6 -5.4 Z";
const PALETTE: &str = "M 0.4 -8.4 C 6 -8.4 9.8 -4.8 9.8 -0.8 C 9.8 2.6 7 3.4 5 3.1 C 2.8 2.8 1.9 4.2 2.7 5.9 C 3.5 7.6 2 8.6 0 8.6 C -5.6 8.6 -9.8 5 -9.8 0.2 C -9.8 -4.8 -5.4 -8.4 0.4 -8.4 Z";
const DROP: &str = "M 0 -9.6 C 1.6 -5.8 6.6 -1.6 6.6 3 C 6.6 6.8 3.6 9.4 0 9.4 C -3.6 9.4 -6.6 6.8 -6.6 3 C -6.6 -1.6 -1.6 -5.8 0 -9.6 Z";
const SPEAKER: &str = "M -9.4 -3 L -5.6 -3 L -0.8 -7.6 C -0.2 -8.2 0.6 -7.8 0.6 -7 L 0.6 7 C 0.6 7.8 -0.2 8.2 -0.8 7.6 L -5.6 3 L -9.4 3 Z";
const HORN: &str = "M 4.6 -1.6 L 8.6 -4.9 C 9.2 -5.4 9.8 -5 9.8 -4.4 L 9.8 4.4 C 9.8 5 9.2 5.4 8.6 4.9 L 4.6 1.6 Z";

/// The one-color symbol.
pub fn solid(icon: Icon) -> &'static [Op] {
    match icon {
        Icon::Studio => &[Add("R -9.8 -6.2 4.4 6.2 2.6"), Add(HORN), Cut("O -2.7 0 3.1"), Add("O -2.7 0 1.5")],
        Icon::Themes => &[Add(PALETTE), Cut("O -5.4 1.4 1.7"), Cut("O -4 -3.4 1.7"), Cut("O 0.8 -5 1.7"), Cut("O 5.2 -2.4 1.7")],
        Icon::Settings => &[Add("G 0 0 9.6 2.5 8"), Cut("O 0 0 3.2")],
        Icon::Game => &[
            Add(PAD),
            CutLine("M -7 -1 L -3.2 -1", 1.6),
            CutLine("M -5.1 -2.9 L -5.1 0.9", 1.6),
            Cut("O 5 -3 1.05"),
            Cut("O 5 0.8 1.05"),
            Cut("O 3.1 -1.1 1.05"),
            Cut("O 6.9 -1.1 1.05"),
        ],
        Icon::Window => &[
            Add("R -9.4 -7.8 9.4 7.8 2"),
            Cut("R -7.6 -3.6 7.6 6 0.7"),
            Cut("O 6.6 -5.7 0.85"),
            Cut("O 3.9 -5.7 0.85"),
            Add("R -5.6 -1.4 -0.4 3.8 0.6"),
            Line("M 1.8 -0.6 L 5.4 -0.6", 1.5),
            Line("M 1.8 2.8 L 4.4 2.8", 1.5),
        ],
        Icon::Screen => &[
            Add("R -9.8 -8.2 9.8 4.8 1.8"),
            Cut("R -7.9 -6.3 7.9 2.9 0.6"),
            Add("M -2.2 4.4 L 2.2 4.4 L 3 7.4 L -3 7.4 Z"),
            Add("R -5.8 6.8 5.8 8.7 0.95"),
        ],
        Icon::Webcam => &[
            Add("O 0 -2 7.6"),
            Cut("O 0 -2 5"),
            Add("O 0 -2 3.1"),
            Cut("O -1.1 -3.1 0.9"),
            Add("M -5.6 9.4 C -5.6 7.2 -3 6.8 0 6.8 C 3 6.8 5.6 7.2 5.6 9.4 Z"),
        ],
        Icon::Image => &[
            Add("R -9.6 -7.8 9.6 7.8 2"),
            Cut("R -7.7 -5.9 7.7 5.9 0.7"),
            Add("O 4 -2.6 1.8"),
            Add("M -7.7 5.9 L -7.7 2.8 L -3 -2.4 L 1.4 2.6 L 3.6 0.6 L 7.7 4.4 L 7.7 5.9 Z"),
        ],
        Icon::Text => &[
            Add("M -1.9 -8.4 L 1.9 -8.4 L 8.2 8.4 L 4.6 8.4 L 3.2 4.4 L -3.2 4.4 L -4.6 8.4 L -8.2 8.4 Z"),
            Cut("M 0 -4.8 L 2.2 1.6 L -2.2 1.6 Z"),
        ],
        Icon::Color => &[Add(DROP), CutLine("A 0 2.8 3.9 100 170", 1.5)],
        Icon::Sound => &[Add(SPEAKER), Line("A 0.6 0 4.2 -48 48", 1.9), Line("A 0.6 0 8.2 -48 48", 1.9)],
        Icon::Files => &[
            Add("M -9.6 -5.6 C -9.6 -6.8 -8.8 -7.4 -7.8 -7.4 L -3.4 -7.4 C -2.4 -7.4 -2 -7 -1.4 -6.2 L -0.6 -5.2 L 7.8 -5.2 C 8.9 -5.2 9.6 -4.4 9.6 -3.4 L 9.6 5.6 C 9.6 6.7 8.8 7.4 7.8 7.4 L -7.8 7.4 C -8.8 7.4 -9.6 6.7 -9.6 5.6 Z"),
            CutLine("M -9.8 -1.9 L 9.8 -1.9", 1.3),
        ],
        Icon::Replay => &[
            Line("A 0.6 0.4 7.4 -138 158", 2.3),
            Add("M -9.8 -7.6 L -1.8 -5.6 L -7.7 0.4 Z"),
            Line("M 0.6 -3.4 L 0.6 1 L 3.8 2.8", 1.9),
        ],
        Icon::Keys => &[
            Add("R -9.8 -6 9.8 6 2.1"),
            Cut("R -7.6 -3.8 -5.4 -1.6 0.5"),
            Cut("R -3.6 -3.8 -1.4 -1.6 0.5"),
            Cut("R 1.4 -3.8 3.6 -1.6 0.5"),
            Cut("R 5.4 -3.8 7.6 -1.6 0.5"),
            Cut("R -7.6 1.2 -5.4 3.4 0.5"),
            Cut("R -3.6 1.2 3.6 3.4 0.5"),
            Cut("R 5.4 1.2 7.6 3.4 0.5"),
        ],
        // A person with open arms.
        Icon::Access => &[
            Add("O 0 -7 2.4"),
            Line("M -7.4 -3 L -2 -1.8 L 2 -1.8 L 7.4 -3", 2.2),
            Add("R -2.5 -2.7 2.5 3 1"),
            Line("M -1.4 2 L -3.6 8.6", 2.3),
            Line("M 1.4 2 L 3.6 8.6", 2.3),
        ],
        // An antenna sending both ways.
        Icon::Live => &[
            Add("O 0 -2 2.4"),
            Add("M -0.9 0 L 0.9 0 L 3.4 9.2 L 1 9.2 L 0 5 L -1 9.2 L -3.4 9.2 Z"),
            Line("A 0 -2 5.4 -50 50", 1.8),
            Line("A 0 -2 9 -50 50", 1.8),
            Line("A 0 -2 5.4 130 230", 1.8),
            Line("A 0 -2 9 130 230", 1.8),
        ],
        Icon::Globe => &[
            Add("O 0 0 9.4"),
            CutLine("M -9.4 0 L 9.4 0", 1.3),
            CutLine("M 0 -9.4 L 0 9.4", 1.3),
            CutLine("M -2.4 -9.4 C -6.4 -4 -6.4 4 -2.4 9.4", 1.3),
            CutLine("M 2.4 -9.4 C 6.4 -4 6.4 4 2.4 9.4", 1.3),
        ],
    }
}

/// The full-color drawing.
pub fn color(icon: Icon) -> &'static [Layer] {
    match icon {
        Icon::Studio => &[
            Body(HORN, 0x9aa9b6, 0x46545f),
            Body("R -9.6 -6 4.8 6.4 2.2", 0x74828f, 0x252d34),
            Shine("R -8.9 -5.3 4.1 -0.4 1.6", 42, 8),
            Body("O -2.5 0.4 4.4", 0xfbfdff, 0x93a1ad),
            Body("O -2.5 0.4 3.2", 0x4f9ce6, 0x0a1f3c),
            Flat("O -1.8 1.9 1.3", 0x63c4ff, 0x2f86d6),
            Shine("O -3.4 -0.8 1.2", 95, 45),
            Flat("O 3.1 -4.2 0.8", 0xff8d7a, 0xd3121c),
        ],
        Icon::Themes => &[
            Body(PALETTE, 0xf9e3bd, 0xb67d3c),
            Shine("M 0.4 -7.6 C 5.4 -7.6 9 -4.4 9 -1 C 4 -3.4 -4 -3.4 -8.9 0 C -8.9 -4.4 -5 -7.6 0.4 -7.6 Z", 55, 10),
            Body("O -5.6 1.4 1.9", 0xff8a78, 0xc81420),
            Body("O -4.2 -3.6 1.9", 0xffe26a, 0xe89a08),
            Body("O 0.6 -5.2 1.9", 0x9fe05a, 0x2f8a14),
            Body("O 5.4 -3 1.9", 0x74c4ff, 0x1560bd),
            Rod("M 9 -9 L 3.4 0.4", 1.7, 0xf0b25e, 0xa85a14),
            Rod("M 3.6 0.2 L 2.6 1.8", 2.0, 0xe9eef2, 0x7e8c98),
            Body("M 3.4 1.4 L 1.8 0.8 C 0.4 2 0.8 4 -0.6 5.2 C 1.6 5.4 3.4 3.8 3.4 1.4 Z", 0x5fb4ff, 0x1450a8),
        ],
        Icon::Settings => &[
            Body("G -1.6 -1.6 8 2 8", 0xf3f7fa, 0x7f909f),
            Body("O -1.6 -1.6 4.6", 0xb4c1cc, 0xe8eef3),
            Body("O -1.6 -1.6 2.2", 0x55636f, 0x8d9ba7),
            Body("G 5.6 5.6 4.3 1.3 8", 0x8fcaf8, 0x1c64b4),
            Body("O 5.6 5.6 1.3", 0x123f78, 0x2f7ac6),
        ],
        Icon::Game => &[
            Body(PAD, 0xffffff, 0xa3b1bd),
            Shine("M -5.4 -4.6 C -3.6 -5.2 -3 -3.8 -1.6 -3.8 L 1.6 -3.8 C 3 -3.8 3.6 -5.2 5.4 -4.6 C 7 -4 8 -1.6 8.6 0.4 C 4 -1.8 -4 -1.8 -8.6 0.4 C -8 -1.6 -7 -4 -5.4 -4.6 Z", 90, 20),
            Rod("M -6.9 -1.1 L -3.3 -1.1", 1.5, 0x5c6a76, 0x323c45),
            Rod("M -5.1 -2.9 L -5.1 0.7", 1.5, 0x5c6a76, 0x323c45),
            Body("O 5.1 -3 1.1", 0xffe26a, 0xe09a08),
            Body("O 5.1 0.8 1.1", 0x9fe05a, 0x2f8a14),
            Body("O 3.2 -1.1 1.1", 0x74c4ff, 0x1560bd),
            Body("O 7 -1.1 1.1", 0xff8a78, 0xc81420),
            Body("O 0 -1.4 1.2", 0xd9f3b4, 0x66b012),
        ],
        Icon::Window => &[
            Body("R -9.6 -8 9.6 8 1.6", 0xbfdef7, 0x4a8fd0),
            Shine("M -9 -7.4 L 2 -7.4 L -3 7.4 L -9 7.4 Z", 45, 12),
            Flat("R 4.8 -7.7 8.6 -5.4 0.5", 0xf5a48f, 0xc22f1c),
            Wire("M 6 -7.1 L 7.4 -6", 0.6, 0xffffff),
            Wire("M 7.4 -7.1 L 6 -6", 0.6, 0xffffff),
            Body("R -8.2 -4.6 8.2 6.6 0.3", 0xffffff, 0xe6eef6),
            Flat("R -7 -3.2 -2.6 5.2 0.3", 0xd9e8f8, 0xbcd4ee),
            Wire("M -1 -2.2 L 6.6 -2.2", 1.1, 0x2f6fbe),
            Wire("M -1 0.6 L 6.6 0.6", 0.9, 0xa9b7c4),
            Wire("M -1 2.6 L 5 2.6", 0.9, 0xa9b7c4),
            Wire("M -1 4.6 L 6 4.6", 0.9, 0xa9b7c4),
        ],
        Icon::Screen => &[
            Body("M -2.4 4 L 2.4 4 L 3.2 7.6 L -3.2 7.6 Z", 0x8896a3, 0xdbe3ea),
            Body("M -6.4 8.8 C -6.4 7.2 -3.4 6.8 0 6.8 C 3.4 6.8 6.4 7.2 6.4 8.8 Z", 0xf4f8fb, 0x8796a4),
            Body("R -9.8 -8.6 9.8 5 1.3", 0x59656f, 0x0f1418),
            Flat("R -8.4 -7.2 8.4 3.4 0.3", 0x1d69bd, 0x54c0f7),
            Flat("M -8.4 3.4 L -8.4 0.4 C -4 -2.6 2 2.4 8.4 -2.4 L 8.4 3.4 Z", 0x7fdcff, 0x9beb8a),
            Shine("M -8.4 -7.2 L 5 -7.2 C 1 -3.4 -4 -1.4 -8.4 -1 Z", 62, 16),
            Flat("O 8.2 4.2 0.4", 0x9dff9d, 0x2fd84a),
        ],
        Icon::Webcam => &[
            Body("M -6 9.4 C -6 7 -3 6.4 0 6.4 C 3 6.4 6 7 6 9.4 Z", 0xc4ced7, 0x5c6a77),
            Body("O 0 -1.8 7.8", 0x76838f, 0x161c21),
            Body("O 0 -1.8 5.4", 0xe9eff4, 0x8b99a6),
            Body("O 0 -1.8 4.2", 0x3f8bd8, 0x081a34),
            Flat("O 0.8 0 1.8", 0x58c0ff, 0x2574c4),
            Shine("M -6.4 -4 C -5 -9.6 5 -9.6 6.4 -4 C 3 -5.8 -3 -5.8 -6.4 -4 Z", 68, 12),
            Shine("O -1.4 -3.4 1.2", 95, 40),
        ],
        Icon::Image => &[
            Body("M -6.6 -8.6 L 9.4 -5.8 L 7.2 6.4 L -8.8 3.6 Z", 0xf1f5f8, 0xb9c6d1),
            Body("R -9.6 -6.6 8 7.8 0.5", 0xffffff, 0xe9eff4),
            Flat("R -8.2 -5.2 6.6 6.4 0.1", 0x2f8fe4, 0xcdefff),
            Flat("O 3 -2.2 1.7", 0xfff6b0, 0xffd23a),
            Flat("M -8.2 6.4 L -8.2 2.8 L -4.4 -1.4 L 0.6 4 L 0.6 6.4 Z", 0x6cc04a, 0x256e20),
            Flat("M -3.4 6.4 L 2 1.2 L 6.6 5 L 6.6 6.4 Z", 0xa4de62, 0x3f9428),
            Shine("M -8.2 -5.2 L 6.6 -5.2 L 6.6 -2.8 C 1 -3.4 -4 -1.6 -8.2 1 Z", 45, 8),
        ],
        Icon::Text => &[
            Body("M -8 -9.4 L 4 -9.4 L 8 -5.4 L 8 9.4 L -8 9.4 Z", 0xffffff, 0xdfe8f0),
            Body("M 4 -9.4 L 8 -5.4 L 4 -5.4 Z", 0xf4f8fb, 0xb4c3d0),
            Body("M -1 -5.4 L 1.4 -5.4 L 6 7 L 3 7 L 2 4 L -2.2 4 L -3.4 7 L -6.2 7 Z M 0.2 -2.2 L 1.4 1.8 L -1.4 1.8 Z", 0x5aaef5, 0x123f94),
        ],
        Icon::Color => &[
            Body(DROP, 0xff9cc9, 0xb80f5f),
            Flat("M -5 4 C -4.4 7 -2 8.4 0.4 8.3 C 3.4 8.2 5.4 6 5.5 3.6 C 3 6.4 -1.6 6.8 -5 4 Z", 0xf0408f, 0xffa9d0),
            Shine("M -0.6 -6 C -2.4 -2.6 -5.2 -0.4 -5 2.8 C -3 3 -1 -1 -0.6 -6 Z", 85, 20),
        ],
        Icon::Sound => &[
            Body("R -9.6 -3.2 -4.8 3.2 0.8", 0x9aa8b5, 0x4a5762),
            Body("M -6 -3 L -0.8 -7.8 C -0.2 -8.4 0.8 -8 0.8 -7 L 0.8 7 C 0.8 8 -0.2 8.4 -0.8 7.8 L -6 3 Z", 0xf7fafc, 0x83929f),
            Shine("M -5.4 -2.8 L 0 -7.4 L 0 -0.4 L -5.4 -0.4 Z", 80, 20),
            Rod("A 0.6 0 4.4 -46 46", 1.5, 0x7fd0ff, 0x1c74cc),
            Rod("A 0.6 0 8.2 -46 46", 1.5, 0x7fd0ff, 0x1c74cc),
        ],
        Icon::Files => &[
            Body("M -9.2 -6.4 C -9.2 -7.4 -8.6 -8 -7.6 -8 L -3 -8 L -1.2 -6 L 7.4 -6 C 8.4 -6 9 -5.4 9 -4.4 L 9 6 L -9.2 6 Z", 0xe9b84a, 0xb97a14),
            Body("R -7 -6.8 6.6 4 0.4", 0xffffff, 0xdce7f1),
            Wire("M -5 -4.8 L 4.4 -4.8", 0.8, 0x9db8d4),
            Body("M -9.8 -1.8 C -9.8 -2.8 -9.2 -3.2 -8.4 -3.2 L 8.4 -3.2 C 9.4 -3.2 9.9 -2.6 9.8 -1.8 L 8.8 6.4 C 8.6 7.4 8 7.8 7.2 7.8 L -7.4 7.8 C -8.2 7.8 -8.8 7.4 -8.9 6.4 Z", 0xfff0b4, 0xeeb02c),
            Shine("M -9 -2.4 L 9 -2.4 L 8.6 1.2 C 3 0.6 -3 1.4 -8.6 3 Z", 70, 12),
        ],
        Icon::Replay => &[
            Body("O 1.4 1.4 7.8", 0xf6f9fb, 0x9aa9b6),
            Body("O 1.4 1.4 6.2", 0xffffff, 0xdfeaf3),
            Wire("M 1.4 -2.6 L 1.4 1.6 L 4.4 3.4", 1.3, 0x35424d),
            Flat("O 1.4 1.6 0.9", 0xe8404a, 0xb0101c),
            Body("M -4.6 5.6 C -7.6 0.2 -5 -5.6 0.6 -6.6 L 0.6 -9.6 L 6 -5 L 0.6 -0.6 L 0.6 -3.4 C -3 -2.8 -4.6 1 -2.6 4.2 Z", 0xa8ea62, 0x2a8a16),
            Shine("M -5 2 C -5.4 -2.4 -2.6 -5.6 1.4 -6 L 1.4 -7.8 L 4.8 -5 C 0 -5.4 -4 -2.6 -5 2 Z", 70, 20),
        ],
        Icon::Keys => &[
            Body("R -9.8 -5.6 9.8 6.6 1.8", 0xf9fbfd, 0x97a6b3),
            Body("R -8 -3.8 -5.4 -1.4 0.4", 0xffffff, 0xc4d0da),
            Body("R -4.7 -3.8 -2.1 -1.4 0.4", 0xffffff, 0xc4d0da),
            Body("R -1.4 -3.8 1.2 -1.4 0.4", 0xffffff, 0xc4d0da),
            Body("R 1.9 -3.8 4.5 -1.4 0.4", 0xffffff, 0xc4d0da),
            Body("R 5.2 -3.8 7.9 -1.4 0.4", 0x9bd2fb, 0x2a78c8),
            Body("R -8 -0.4 -5.4 2 0.4", 0xffffff, 0xc4d0da),
            Body("R -4.7 -0.4 -2.1 2 0.4", 0xffffff, 0xc4d0da),
            Body("R -1.4 -0.4 1.2 2 0.4", 0xffffff, 0xc4d0da),
            Body("R 1.9 -0.4 7.9 2 0.4", 0xffffff, 0xc4d0da),
            Body("R -5.4 3 5.4 5 0.4", 0xffffff, 0xc4d0da),
        ],
        Icon::Access => &[
            Body("O 0 0 9.6", 0x7cc6fa, 0x0f4fa8),
            Flat("O 0 -5 1.7", 0xffffff, 0xf0f6fc),
            Wire("M -5.6 -2 L -1.6 -1.2 L 1.6 -1.2 L 5.6 -2", 1.7, 0xffffff),
            Flat("R -1.9 -2 1.9 2.2 0.6", 0xffffff, 0xf0f6fc),
            Wire("M -1 1.6 L -2.8 6.4", 1.8, 0xf4f9fd),
            Wire("M 1 1.6 L 2.8 6.4", 1.8, 0xf4f9fd),
            Shine("M -8.4 -1.6 C -7.6 -10.4 7.6 -10.4 8.4 -1.6 C 4 -3.6 -4 -3.6 -8.4 -1.6 Z", 52, 10),
        ],
        Icon::Live => &[
            Rod("M 0 -1 L -3.6 9", 1.5, 0xdfe6ec, 0x6d7c89),
            Rod("M 0 -1 L 3.6 9", 1.5, 0xdfe6ec, 0x6d7c89),
            Rod("M -2.4 5.6 L 2.4 5.6", 1.1, 0xb9c5cf, 0x7d8b97),
            Body("O 0 -2.4 2.6", 0xff9a86, 0xc00f1b),
            Shine("O -0.6 -3.2 1.1", 85, 25),
            Rod("A 0 -2.4 5.6 -46 46", 1.4, 0x8fd4ff, 0x1f77cc),
            Rod("A 0 -2.4 9 -46 46", 1.4, 0x8fd4ff, 0x1f77cc),
            Rod("A 0 -2.4 5.6 134 226", 1.4, 0x8fd4ff, 0x1f77cc),
            Rod("A 0 -2.4 9 134 226", 1.4, 0x8fd4ff, 0x1f77cc),
        ],
        Icon::Globe => &[
            Body("O 0 0 9.6", 0x7fd2ff, 0x0d4a9e),
            Flat("M -7.6 -4.4 C -5.6 -7.6 -2 -8.8 0.4 -8.2 C 1.4 -6.6 -1 -6 -0.6 -4.4 C 0 -2.6 -2.6 -2.6 -2.4 -0.6 C -2.2 1 -4.6 0.6 -5.4 -0.6 C -6.4 -2 -8 -2.4 -7.6 -4.4 Z", 0xc4f08a, 0x3f9a26),
            Flat("M -3 2 C -0.6 1 2 2.4 1.8 4.4 C 1.6 6.4 -0.4 8.4 -1.6 8.6 C -2.6 6.6 -4.4 4 -3 2 Z", 0x8fd85a, 0x2f861c),
            Flat("M 3.4 -5.4 C 5.6 -6 8 -3.4 8.4 -0.6 C 8.6 2 7.4 4.4 6.2 5 C 5 3.4 5.8 1.4 4.4 0.4 C 2.6 -0.8 2 -4.4 3.4 -5.4 Z", 0xb4e87a, 0x3a9422),
            Shine("M -8.4 -1.8 C -7.4 -10.4 7.4 -10.4 8.4 -1.8 C 4 -4 -4 -4 -8.4 -1.8 Z", 62, 12),
        ],
    }
}
