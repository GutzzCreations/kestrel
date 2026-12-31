//! The artwork of the main icons, on a grid from -10 to 10. Every icon has one design in four
//! layers, so all finishes show the same drawing: its outline, its details, the area inside, and
//! a filled version for tiles and small sizes.

use super::{
    art::Icon,
    raster::Op::{self, *},
};

/// Line width that suits a 15-point sign.
pub const W: f32 = 1.7;

pub struct Art {
    /// The outline.
    pub frame: &'static [Op],
    /// What is inside or beside it.
    pub detail: &'static [Op],
    /// The area the outline encloses, or nothing.
    pub fill: &'static str,
    /// The filled version.
    pub solid: &'static [Op],
}

const CAMERA: &str = "R -9.2 -6.2 3.8 6.2 2.6";
const LENS: &str = "M 3.8 -1.8 L 7.7 -4.5 C 8.4 -5 9.2 -4.6 9.2 -3.7 L 9.2 3.7 C 9.2 4.6 8.4 5 7.7 4.5 L 3.8 1.8";
const PALETTE: &str = "M 0 -8.8 C 5 -8.8 8.8 -5.5 8.8 -1.1 C 8.8 1.9 6.5 3.5 4.1 3.5 L 2.5 3.5 C 0.9 3.5 0.3 4.8 1.1 6.1 C 1.9 7.4 1.4 8.8 0 8.8 C -5 8.8 -8.8 4.9 -8.8 0 C -8.8 -4.9 -5 -8.8 0 -8.8 Z";
const PAD: &str = "M -4.6 -5.6 L 4.6 -5.6 C 7.4 -5.6 8.6 -3.8 9 -1 L 9.5 2.8 C 9.8 5.6 6.9 6.9 5.2 4.9 L 3.5 2.9 L -3.5 2.9 L -5.2 4.9 C -6.9 6.9 -9.8 5.6 -9.5 2.8 L -9 -1 C -8.6 -3.8 -7.4 -5.6 -4.6 -5.6 Z";
const DROP: &str = "M 0 -9 C 2.8 -5.6 6.6 -2 6.6 2.4 C 6.6 6.2 3.7 8.8 0 8.8 C -3.7 8.8 -6.6 6.2 -6.6 2.4 C -6.6 -2 -2.8 -5.6 0 -9 Z";
const SPEAKER: &str = "M -9 -3 L -5.4 -3 L -0.6 -7.2 L -0.6 7.2 L -5.4 3 L -9 3 Z";
const FOLDER: &str = "M -9 5 L -9 -5.2 C -9 -6.5 -8.1 -7.4 -6.8 -7.4 L -3.8 -7.4 C -3 -7.4 -2.4 -7.1 -1.9 -6.4 L -0.6 -4.7 L 6.8 -4.7 C 8.1 -4.7 9 -3.8 9 -2.5 L 9 5 C 9 6.3 8.1 7.2 6.8 7.2 L -6.8 7.2 C -8.1 7.2 -9 6.3 -9 5 Z";
const HILLS: &str = "M -8.8 4.6 L -4.5 0 C -3.8 -0.8 -2.8 -0.8 -2.1 0 L 4.4 7.2";
const HILL: &str = "M 1.6 4.1 L 4 1.7 C 4.7 1 5.7 1 6.4 1.7 L 8.8 4.1";

pub fn art(icon: Icon) -> Art {
    const fn art(frame: &'static [Op], detail: &'static [Op], fill: &'static str, solid: &'static [Op]) -> Art {
        Art { frame, detail, fill, solid }
    }
    match icon {
        Icon::Studio => art(
            &[Line(CAMERA, W), Line(LENS, W)],
            &[Add("O -2.7 0 1.9")],
            "R -9.2 -6.2 3.8 6.2 2.6 M 3.8 -1.8 L 7.7 -4.5 C 8.4 -5 9.2 -4.6 9.2 -3.7 L 9.2 3.7 C 9.2 4.6 8.4 5 7.7 4.5 L 3.8 1.8 Z",
            &[Add("R -10 -7 4 7 3.2"), Add("M 5.4 -2 L 8.6 -4.3 C 9.3 -4.8 10 -4.4 10 -3.6 L 10 3.6 C 10 4.4 9.3 4.8 8.6 4.3 L 5.4 2 Z"), Cut("O -3 0 2.4")],
        ),
        Icon::Themes => art(
            &[Line(PALETTE, W)],
            &[Add("O -4.7 -0.2 1.45"), Add("O -2 -4.6 1.45"), Add("O 3 -4.6 1.45")],
            PALETTE,
            &[Add(PALETTE), Line(PALETTE, 1.4), Cut("O -4.9 -0.1 1.6"), Cut("O -2.2 -4.7 1.6"), Cut("O 3 -4.7 1.6")],
        ),
        Icon::Settings => art(
            &[Line("G 0 0 9 2.1 6", W)],
            &[Line("O 0 0 2.9", W)],
            "G 0 0 9 2.1 6",
            &[Add("G 0 0 9.8 2.2 6"), Cut("O 0 0 3.1")],
        ),
        Icon::Sliders => art(
            &[
                Line("M -8.8 -5.8 L 0.4 -5.8", W), Line("M 5.8 -5.8 L 8.8 -5.8", W),
                Line("M -8.8 0 L -6.2 0", W), Line("M -0.8 0 L 8.8 0", W),
                Line("M -8.8 5.8 L 1.4 5.8", W), Line("M 6.8 5.8 L 8.8 5.8", W),
            ],
            &[Line("O 3.1 -5.8 2.3", W), Line("O -3.5 0 2.3", W), Line("O 4.1 5.8 2.3", W)],
            "O 3.1 -5.8 2.3 O -3.5 0 2.3 O 4.1 5.8 2.3",
            &[
                Line("M -8.6 -5.8 L 8.6 -5.8", 2.1), Line("M -8.6 0 L 8.6 0", 2.1), Line("M -8.6 5.8 L 8.6 5.8", 2.1),
                Cut("O 3.1 -5.8 3.7"), Cut("O -3.5 0 3.7"), Cut("O 4.1 5.8 3.7"),
                Add("O 3.1 -5.8 2.7"), Add("O -3.5 0 2.7"), Add("O 4.1 5.8 2.7"),
            ],
        ),
        Icon::Game => art(
            &[Line(PAD, W)],
            &[Line("M -6.1 -1.5 L -2.7 -1.5", 1.5), Line("M -4.4 -3.2 L -4.4 0.2", 1.5), Add("O 3.1 -0.4 1.15"), Add("O 5.5 -2.6 1.15")],
            PAD,
            &[
                Add(PAD), Line(PAD, 1.4),
                CutLine("M -6.3 -1.5 L -2.7 -1.5", 1.6), CutLine("M -4.5 -3.3 L -4.5 0.3", 1.6), Cut("O 3.1 -0.3 1.25"), Cut("O 5.6 -2.7 1.25"),
            ],
        ),
        Icon::Window => art(
            &[Line("R -8.8 -7.4 8.8 7.4 2.3", W)],
            &[Line("M -8 -3 L 8 -3", 1.5), Add("O -5.9 -5.2 0.85"), Add("O -3.1 -5.2 0.85")],
            "R -8.8 -7.4 8.8 7.4 2.3",
            &[Add("R -9.6 -8.2 9.6 8.2 3"), CutLine("M -10.4 -3.1 L 10.4 -3.1", 1.5), Cut("O -6.3 -5.6 1"), Cut("O -3.2 -5.6 1")],
        ),
        Icon::Screen => art(
            &[Line("R -9 -7.8 9 4.2 2.2", W)],
            &[Line("M 0 4.4 L 0 8", W), Line("M -4.2 8.2 L 4.2 8.2", W)],
            "R -9 -7.8 9 4.2 2.2",
            &[Add("R -9.8 -8.6 9.8 4.6 2.8"), Add("R -1.5 4 1.5 7.4 0.2"), Add("R -5.2 6.8 5.2 8.9 1")],
        ),
        Icon::Webcam => art(
            &[Line("O 0 -1.8 7", W), Line("M -3.4 4.6 L -5 8.6 L 5 8.6 L 3.4 4.6", W)],
            &[Line("O 0 -1.8 2.7", W)],
            "O 0 -1.8 7",
            &[Add("O 0 -2 7.8"), Cut("O 0 -2 4.4"), Add("O 0 -2 2.2"), Add("M -3.6 6.8 L 3.6 6.8 L 5.2 9.6 L -5.2 9.6 Z")],
        ),
        Icon::Image => art(
            &[Line("R -8.8 -7.4 8.8 7.4 2.3", W)],
            &[Line(HILLS, 1.5), Line(HILL, 1.5), Add("O 3.9 -3.3 1.6")],
            "R -8.8 -7.4 8.8 7.4 2.3",
            &[Add("R -9.6 -8.2 9.6 8.2 3"), Cut("O 4.1 -3.4 1.9"), CutLine("M -9.6 4.6 L -4.5 -0.6 C -3.8 -1.4 -2.8 -1.4 -2.1 -0.6 L 6 8.2", 1.5), CutLine("M 1.8 3.7 L 4 1.5 C 4.7 0.8 5.7 0.8 6.4 1.5 L 9.6 4.7", 1.5)],
        ),
        Icon::Text => art(
            &[Line("M 0 -7.4 L 0 7.4", 1.9), Line("M -7.2 -4.6 L -7.2 -7.4 L 7.2 -7.4 L 7.2 -4.6", 1.9)],
            &[Line("M -3 7.4 L 3 7.4", 1.9)],
            "",
            &[Line("M 0 -6.8 L 0 7.2", 2.8), Line("M -7 -4.2 L -7 -7 L 7 -7 L 7 -4.2", 2.6), Line("M -3.2 7.2 L 3.2 7.2", 2.6)],
        ),
        Icon::Color => art(
            &[Line(DROP, W)],
            &[Line("M -3 3 C -3 4.8 -1.8 5.9 0 5.9", W)],
            DROP,
            &[Add(DROP), Line(DROP, 1.2), CutLine("M -3.4 2.8 C -3.4 4.9 -2 6 0 6", 1.7)],
        ),
        Icon::Sound => art(
            &[Line(SPEAKER, W)],
            &[Line("A 0 0 4.2 -46 46", W), Line("A 0 0 8.4 -46 46", W)],
            SPEAKER,
            &[Add(SPEAKER), Line(SPEAKER, 1.7), Line("A 0 0 4.6 -46 46", 2.0), Line("A 0 0 8.8 -46 46", 2.0)],
        ),
        Icon::Files => art(
            &[Line(FOLDER, W)],
            &[Line("M -8.2 -0.9 L 8.2 -0.9", 1.5)],
            FOLDER,
            &[Add(FOLDER), Line(FOLDER, 1.4), CutLine("M -10.6 -1.3 L 10.6 -1.3", 1.5)],
        ),
        Icon::Replay => art(
            &[Line("A 0 0 7.8 -137 180", W), Line("M -5.7 -5.3 L -7.6 -3.4", W), Line("M -7.8 -7.8 L -7.8 -3.2 L -3.2 -3.2", W)],
            &[Line("M 0 -4.3 L 0 0 L 3.2 1.8", W)],
            "O 0 0 7.8",
            &[Line("A 0 0 7.8 -137 180", 2.4), Line("M -5.7 -5.3 L -7.4 -3.6", 2.4), Line("M -8 -8.2 L -8 -3.2 L -3 -3.2", 2.4), Line("M 0 -4.4 L 0 0.2 L 3.2 2", 2.3)],
        ),
        Icon::Keys => art(
            &[Line("R -9 -6 9 6 2.3", W)],
            &[Add("O -5.4 -2.1 1"), Add("O -1.8 -2.1 1"), Add("O 1.8 -2.1 1"), Add("O 5.4 -2.1 1"), Line("M -4 2.3 L 4 2.3", 1.6)],
            "R -9 -6 9 6 2.3",
            &[Add("R -9.8 -6.8 9.8 6.8 3"), Cut("O -5.7 -2.4 1.15"), Cut("O -1.9 -2.4 1.15"), Cut("O 1.9 -2.4 1.15"), Cut("O 5.7 -2.4 1.15"), CutLine("M -4.2 2.6 L 4.2 2.6", 1.8)],
        ),
        Icon::Access => art(
            &[Line("O 0 0 8.8", W)],
            &[Add("O 0 -4.7 1.4"), Line("M -4.6 -1.9 L 0 -1 L 4.6 -1.9", 1.5), Line("M 0 -1 L 0 1.4 L -2.3 5.4", 1.5), Line("M 0 1.4 L 2.3 5.4", 1.5)],
            "O 0 0 8.8",
            &[Add("O 0 0 9.6"), Cut("O 0 -5 1.7"), CutLine("M -5 -2 L 0 -1 L 5 -2", 1.7), CutLine("M 0 -1 L 0 1.4 L -2.5 5.8", 1.7), CutLine("M 0 1.4 L 2.5 5.8", 1.7)],
        ),
        Icon::Live => art(
            &[Line("A 0 0 5 -46 46", W), Line("A 0 0 5 134 226", W), Line("A 0 0 8.9 -46 46", W), Line("A 0 0 8.9 134 226", W)],
            &[Add("O 0 0 2.1")],
            "",
            &[Add("O 0 0 2.5"), Line("A 0 0 5.4 -46 46", 2.1), Line("A 0 0 5.4 134 226", 2.1), Line("A 0 0 9.2 -46 46", 2.1), Line("A 0 0 9.2 134 226", 2.1)],
        ),
        Icon::Globe => art(
            &[Line("O 0 0 8.8", W)],
            &[Line("M -8.2 0 L 8.2 0", 1.4), Line("M 0 -8.2 C -4.6 -4 -4.6 4 0 8.2", 1.4), Line("M 0 -8.2 C 4.6 -4 4.6 4 0 8.2", 1.4)],
            "O 0 0 8.8",
            &[Add("O 0 0 9.6"), CutLine("M -10 0 L 10 0", 1.4), CutLine("M 0 -9.8 C -5 -4.2 -5 4.2 0 9.8", 1.4), CutLine("M 0 -9.8 C 5 -4.2 5 4.2 0 9.8", 1.4)],
        ),
    }
}
