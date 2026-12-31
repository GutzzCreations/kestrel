//! A small painter for icons. Shapes are distance fields: every pixel knows how far it is from the
//! edge, which gives smooth edges at any size, and also carving, bevels, glows and shadows.

use egui::{Color32, ColorImage, Pos2, Vec2, pos2, vec2};

/// Straight pieces that outline a shape or run along a stroke.
pub struct Shape {
    /// Start, direction, and one over the squared length.
    edges: Vec<(Pos2, Vec2, f32)>,
    /// Half the width, for strokes. Fills have none.
    stroke: Option<f32>,
}

impl Shape {
    pub fn fill(path: &str) -> Self {
        Self::new(path, None)
    }

    pub fn stroke(path: &str, width: f32) -> Self {
        Self::new(path, Some(width / 2.0))
    }

    /// Reads `M x y`, `L x y`, `C` curves and `Z`, all absolute, as in SVG, and four shorthands:
    /// `O x y r` circle, `R x0 y0 x1 y1 r` rounded box, `A x y r from to` arc in degrees,
    /// `G x y r depth teeth` gear.
    fn new(path: &str, stroke: Option<f32>) -> Self {
        let mut words = path.split_ascii_whitespace();
        let mut lines: Vec<(Vec<Pos2>, bool)> = Vec::new();
        while let Some(op) = words.next() {
            let mut n = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or_else(|| panic!("number missing in {path}"));
            match op {
                "M" => lines.push((vec![pos2(n(), n())], false)),
                "L" => {
                    let p = pos2(n(), n());
                    lines.last_mut().unwrap().0.push(p);
                }
                "C" => {
                    let (b, c, d) = (pos2(n(), n()), pos2(n(), n()), pos2(n(), n()));
                    let line = &mut lines.last_mut().unwrap().0;
                    let a = *line.last().unwrap();
                    line.extend((1..=10).map(|i| {
                        let t = i as f32 / 10.0;
                        let u = 1.0 - t;
                        (a.to_vec2() * u * u * u + b.to_vec2() * 3.0 * u * u * t + c.to_vec2() * 3.0 * u * t * t + d.to_vec2() * t * t * t)
                            .to_pos2()
                    }));
                }
                "Z" => lines.last_mut().unwrap().1 = true,
                "O" => {
                    let (c, r) = (pos2(n(), n()), n());
                    lines.push((arc(c, r, 0.0, 360.0, 36), true));
                }
                "A" => {
                    let (c, r, from, to) = (pos2(n(), n()), n(), n(), n());
                    lines.push((arc(c, r, from, to, ((to - from).abs() / 10.0).ceil() as usize), false));
                }
                "R" => {
                    let (x0, y0, x1, y1, r) = (n(), n(), n(), n(), n().max(0.001));
                    let mut p = Vec::new();
                    for (x, y, from) in [(x1 - r, y0 + r, 270.0), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)] {
                        p.extend(arc(pos2(x, y), r, from, from + 90.0, 6));
                    }
                    lines.push((p, true));
                }
                "G" => {
                    let (c, r, depth, teeth) = (pos2(n(), n()), n(), n(), n());
                    let step = std::f32::consts::TAU / teeth;
                    let p = (0..teeth as usize).flat_map(|i| {
                        let a = i as f32 * step - std::f32::consts::FRAC_PI_2;
                        [(-0.29, r - depth), (-0.19, r), (0.19, r), (0.29, r - depth), (0.5, r - depth * 1.06)]
                            .map(|(t, r)| c + Vec2::angled(a + t * step) * r)
                    });
                    lines.push((p.collect(), true));
                }
                _ => panic!("unknown {op} in {path}"),
            }
        }
        let mut edges = Vec::new();
        for (line, closed) in &lines {
            let mut add = |a: Pos2, b: Pos2| edges.push((a, b - a, 1.0 / (b - a).length_sq().max(1e-9)));
            line.windows(2).for_each(|w| add(w[0], w[1]));
            if *closed || stroke.is_none() {
                add(*line.last().unwrap(), line[0]);
            } else if line.len() == 1 {
                add(line[0], line[0]);
            }
        }
        Self { edges, stroke }
    }

    /// Distance to the edge, negative inside.
    pub fn distance(&self, p: Pos2) -> f32 {
        let (mut best, mut inside) = (f32::MAX, false);
        for (a, d, k) in &self.edges {
            let v = p - *a;
            let t = (v.dot(*d) * k).clamp(0.0, 1.0);
            best = best.min((v - *d * t).length_sq());
            if (a.y > p.y) != (a.y + d.y > p.y) && p.x < a.x + d.x * (p.y - a.y) / d.y {
                inside = !inside;
            }
        }
        match self.stroke {
            Some(half) => best.sqrt() - half,
            None if inside => -best.sqrt(),
            None => best.sqrt(),
        }
    }
}

fn arc(c: Pos2, r: f32, from: f32, to: f32, steps: usize) -> Vec<Pos2> {
    // A full turn ends where it began, and that point is not needed twice.
    let last = if (to - from).abs() >= 360.0 { steps - 1 } else { steps };
    (0..=last).map(|i| c + Vec2::angled((from + (to - from) * i as f32 / steps as f32).to_radians()) * r).collect()
}

/// How one shape joins the ones before it.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Add(&'static str),
    Cut(&'static str),
    Line(&'static str, f32),
    CutLine(&'static str, f32),
}

/// A color with straight alpha, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink(pub [f32; 3], pub f32);

pub const WHITE: Ink = Ink([1.0; 3], 1.0);
pub const BLACK: Ink = Ink([0.0; 3], 1.0);

pub fn ink(v: u32) -> Ink {
    Ink([v >> 16, v >> 8, v].map(|v| (v & 255) as f32 / 255.0), 1.0)
}

impl From<Color32> for Ink {
    fn from(c: Color32) -> Self {
        Ink([c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0), 1.0)
    }
}

impl Ink {
    pub fn to(self, o: Ink, t: f32) -> Ink {
        let t = t.clamp(0.0, 1.0);
        Ink([0, 1, 2].map(|i| self.0[i] + (o.0[i] - self.0[i]) * t), self.1 + (o.1 - self.1) * t)
    }

    pub fn a(self, alpha: f32) -> Ink {
        Ink(self.0, self.1 * alpha)
    }

    pub fn lighter(self, t: f32) -> Ink {
        self.to(Ink([1.0; 3], self.1), t)
    }

    pub fn darker(self, t: f32) -> Ink {
        self.to(Ink([0.0; 3], self.1), t)
    }
}

/// How much of a pixel a shape covers, from the distance to its edge in pixels.
pub fn cover(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distances from every pixel to a shape, in pixels.
pub struct Field {
    n: usize,
    d: Vec<f32>,
}

impl Field {
    /// `half` is how many pixels ten grid units take. The grid's origin is in the middle.
    pub fn new(n: usize, half: f32, shape: impl Fn(Pos2) -> f32) -> Self {
        let k = half / 10.0;
        let mid = n as f32 / 2.0;
        let at = |i: usize| pos2(((i % n) as f32 + 0.5 - mid) / k, ((i / n) as f32 + 0.5 - mid) / k);
        Self { n, d: (0..n * n).map(|i| shape(at(i)) * k).collect() }
    }

    pub fn of(n: usize, half: f32, ops: &[Op], weight: f32) -> Self {
        let shapes: Vec<_> = ops
            .iter()
            .map(|op| match op {
                Op::Add(p) => (Shape::fill(p), false),
                Op::Cut(p) => (Shape::fill(p), true),
                Op::Line(p, w) => (Shape::stroke(p, w * weight), false),
                Op::CutLine(p, w) => (Shape::stroke(p, w * weight), true),
            })
            .collect();
        Self::new(n, half, |p| {
            shapes.iter().fold(f32::MAX, |d, (s, cut)| if *cut { d.max(-s.distance(p)) } else { d.min(s.distance(p)) })
        })
    }

    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.d[y * self.n + x]
    }

    /// The distance some pixels away. Used for light and shade along edges.
    pub fn near(&self, x: usize, y: usize, dx: f32, dy: f32) -> f32 {
        let m = self.n as f32 - 1.0;
        let (fx, fy) = ((x as f32 + dx).clamp(0.0, m), (y as f32 + dy).clamp(0.0, m));
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.n - 1), (y0 + 1).min(self.n - 1));
        let (tx, ty) = (fx.fract(), fy.fract());
        let row = |y| self.at(x0, y) * (1.0 - tx) + self.at(x1, y) * tx;
        row(y0) * (1.0 - ty) + row(y1) * ty
    }

    /// Which way the surface leans at a beveled edge: 1 toward light from the top left, -1 away.
    pub fn slope(&self, x: usize, y: usize) -> f32 {
        let gx = self.near(x, y, 1.0, 0.0) - self.near(x, y, -1.0, 0.0);
        let gy = self.near(x, y, 0.0, 1.0) - self.near(x, y, 0.0, -1.0);
        let len = gx.hypot(gy).max(1e-4);
        -(gx * 0.5 + gy * 0.866) / len
    }
}

/// A square picture under construction, premultiplied.
pub struct Canvas {
    pub n: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(n: usize) -> Self {
        Self { n, px: vec![[0.0; 4]; n * n] }
    }

    /// Lays `ink` over one pixel.
    pub fn over(&mut self, x: usize, y: usize, ink: Ink, cover: f32) {
        let a = (ink.1 * cover).clamp(0.0, 1.0);
        if a > 0.0 {
            let p = &mut self.px[y * self.n + x];
            for i in 0..3 {
                p[i] = ink.0[i] * a + p[i] * (1.0 - a);
            }
            p[3] = a + p[3] * (1.0 - a);
        }
    }

    /// Paints every pixel. `shade` gets the pixel and its place from -1 to 1 across `half` pixels.
    pub fn paint(&mut self, half: f32, shade: impl Fn(usize, usize, f32, f32) -> (Ink, f32)) {
        let mid = self.n as f32 / 2.0;
        for y in 0..self.n {
            for x in 0..self.n {
                let (u, v) = ((x as f32 + 0.5 - mid) / half, (y as f32 + 0.5 - mid) / half);
                let (ink, cover) = shade(x, y, u, v);
                self.over(x, y, ink, cover);
            }
        }
    }

    /// Puts a soft shadow of everything so far behind it.
    pub fn shadow(&mut self, down: f32, blur: f32, ink: Ink) {
        let n = self.n;
        let mut a: Vec<f32> = self.px.iter().map(|p| p[3]).collect();
        let r = (blur / 2.0).round().max(1.0) as isize;
        // Two passes of a box in each direction come close to a round blur.
        for _ in 0..2 {
            for (step, line) in [(1, n), (n, 1)] {
                let old = a.clone();
                for i in 0..n {
                    for j in 0..n {
                        let sum: f32 = (-r..=r)
                            .map(|k| j as isize + k)
                            .filter(|k| (0..n as isize).contains(k))
                            .map(|k| old[i * line + k as usize * step])
                            .sum();
                        a[i * line + j * step] = sum / (2 * r + 1) as f32;
                    }
                }
            }
        }
        let down = down.round() as usize;
        for y in 0..n {
            for x in 0..n {
                let s = if y >= down { a[(y - down) * n + x] * ink.1 } else { 0.0 };
                let p = &mut self.px[y * n + x];
                let under = s * (1.0 - p[3]);
                for i in 0..3 {
                    p[i] += ink.0[i] * under;
                }
                p[3] += under;
            }
        }
    }

    /// Turns the picture into hard squares of `cell` pixels.
    pub fn pixelate(&mut self, cell: usize) {
        let n = self.n;
        // Squares spread out from the middle, so what is even stays even.
        let shift = (cell - (n / 2) % cell) % cell;
        let mut out = vec![[0.0; 4]; self.px.len()];
        let groups = (n + shift).div_ceil(cell);
        for (gy, gx) in (0..groups).flat_map(|y| (0..groups).map(move |x| (y, x))) {
            let span = |g: usize| (g * cell).saturating_sub(shift)..((g + 1) * cell - shift).min(n);
            let mut mean = [0.0; 4];
            for (y, x) in span(gy).flat_map(|y| span(gx).map(move |x| (y, x))) {
                (0..4).for_each(|k| mean[k] += self.px[y * n + x][k] / (cell * cell) as f32);
            }
            let hard = if mean[3] > 0.45 { mean.map(|v| v / mean[3]) } else { [0.0; 4] };
            for (y, x) in span(gy).flat_map(|y| span(gx).map(move |x| (y, x))) {
                out[y * n + x] = hard;
            }
        }
        self.px = out;
    }

    pub fn image(&self) -> ColorImage {
        let px = self.px.iter().map(|p| {
            let [r, g, b, a] = p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            Color32::from_rgba_premultiplied(r, g, b, a)
        });
        ColorImage::new([self.n, self.n], px.collect())
    }

    /// Share of the picture that is painted.
    #[cfg(test)]
    pub fn ink_share(&self) -> f32 {
        self.px.iter().map(|p| p[3]).sum::<f32>() / self.px.len() as f32
    }
}

/// Distance to a rounded box around the middle.
pub fn round_box(u: f32, v: f32, half: Vec2, r: f32) -> f32 {
    let q = vec2(u.abs(), v.abs()) - half + Vec2::splat(r);
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.06, "{a} is not {b}");
    }

    #[test]
    fn distances_are_right_inside_outside_and_around_holes() {
        let ring = Shape::fill("O 0 0 9 O 0 0 5");
        near(ring.distance(pos2(12.0, 0.0)), 3.0);
        near(ring.distance(pos2(0.0, 7.0)), -2.0);
        near(ring.distance(pos2(0.0, 0.0)), 5.0);
        let line = Shape::stroke("M -5 0 L 5 0", 2.0);
        near(line.distance(pos2(0.0, 3.0)), 2.0);
        near(line.distance(pos2(8.0, 0.0)), 2.0);
        near(line.distance(pos2(0.0, 0.0)), -1.0);
        near(Shape::fill("R -6 -4 6 4 1").distance(pos2(0.0, 6.0)), 2.0);
    }

    #[test]
    fn painting_covers_the_right_area() {
        let f = Field::of(100, 50.0, &[Op::Add("O 0 0 5")], 1.0);
        let mut c = Canvas::new(100);
        c.paint(50.0, |x, y, _, _| (WHITE, cover(f.at(x, y))));
        assert!((c.ink_share() - std::f32::consts::PI * 0.0625).abs() < 0.003);
        c.shadow(3.0, 6.0, BLACK.a(0.5));
        assert!(c.ink_share() > 0.2, "a shadow shows around it");
        c.pixelate(4);
        assert!(c.image().pixels().iter().all(|p| p.a() == 0 || p.a() == 255));
    }
}
