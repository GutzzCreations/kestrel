//! What a change of scenes looks like at each moment.

use crate::model::{Direction, TransitionKind};

/// One of the two scenes, placed on the canvas. Positions run from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub old: bool,
    pub rect: [f32; 4],
    /// The part of the scene that is shown there.
    pub part: [f32; 4],
    pub opacity: f32,
}

const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// The picture at `t`, which runs from 0 to 1, from bottom to top over black.
pub fn layers(kind: TransitionKind, to: Direction, t: f32) -> Vec<Layer> {
    let t = t.clamp(0.0, 1.0);
    let ease = t * t * (3.0 - 2.0 * t);
    let layer = |old, rect, opacity| Layer { old, rect, part: WHOLE, opacity };
    let (dx, dy) = match to {
        Direction::Left => (-1.0, 0.0),
        Direction::Right => (1.0, 0.0),
        Direction::Up => (0.0, -1.0),
        Direction::Down => (0.0, 1.0),
    };
    let moved = |by: f32| [dx * by, dy * by, 1.0 + dx * by, 1.0 + dy * by];
    let (old, new) = (layer(true, WHOLE, 1.0), layer(false, WHOLE, 1.0));
    match kind {
        TransitionKind::Cut => vec![new],
        TransitionKind::Fade => vec![old, layer(false, WHOLE, t)],
        TransitionKind::Black if t < 0.5 => vec![layer(true, WHOLE, 1.0 - 2.0 * t)],
        TransitionKind::Black => vec![layer(false, WHOLE, 2.0 * t - 1.0)],
        TransitionKind::Slide => vec![layer(true, moved(ease), 1.0), layer(false, moved(ease - 1.0), 1.0)],
        TransitionKind::Cover => vec![old, layer(false, moved(ease - 1.0), 1.0)],
        TransitionKind::Wipe => {
            let part = match to {
                Direction::Left => [1.0 - ease, 0.0, 1.0, 1.0],
                Direction::Right => [0.0, 0.0, ease, 1.0],
                Direction::Up => [0.0, 1.0 - ease, 1.0, 1.0],
                Direction::Down => [0.0, 0.0, 1.0, ease],
            };
            vec![old, Layer { old: false, rect: part, part, opacity: 1.0 }]
        }
        TransitionKind::Zoom => {
            let grow = 0.3 * ease;
            vec![layer(true, [-grow, -grow, 1.0 + grow, 1.0 + grow], 1.0), layer(false, WHOLE, ease)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_transition_leads_from_one_scene_to_the_other() {
        for (kind, name) in TransitionKind::ALL {
            for to in [Direction::Left, Direction::Right, Direction::Up, Direction::Down] {
                let visible = |t: f32| {
                    let area = |l: &Layer| {
                        let side = |a: f32, b: f32| (b.min(1.0) - a.max(0.0)).max(0.0);
                        side(l.rect[0], l.rect[2]) * side(l.rect[1], l.rect[3]) * l.opacity
                    };
                    let all = layers(kind, to, t);
                    let of = |old| all.iter().filter(|l| l.old == old).map(area).sum::<f32>();
                    (of(true), of(false))
                };
                let (start, end) = (visible(0.0), visible(1.0));
                if kind != TransitionKind::Cut {
                    assert!((start.0 - 1.0).abs() < 1e-5 && start.1 < 1e-5, "{name} starts with {start:?}");
                }
                assert!((end.1 - 1.0).abs() < 1e-5, "{name} ends with {end:?}");
                assert!(kind == TransitionKind::Cut || visible(0.75).1 > 0.4, "{name}");
            }
        }
    }
}
