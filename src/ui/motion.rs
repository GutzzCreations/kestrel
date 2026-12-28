//! Movement that starts fast and settles softly. It asks for new frames only while something moves,
//! and jumps straight to the end when animations are off.

use egui::{Context, Id, Response, Ui};

#[derive(Clone, Copy)]
struct Run {
    from: f32,
    to: f32,
    since: f64,
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Follows `target`, taking about `seconds` to arrive. The first call starts where it should be.
pub fn follow(ctx: &Context, id: Id, target: f32, seconds: f32) -> f32 {
    follow_from(ctx, id, target, target, seconds)
}

/// The same, but the first call starts at `first`.
pub fn follow_from(ctx: &Context, id: Id, first: f32, target: f32, seconds: f32) -> f32 {
    let id = id.with("motion");
    let now = ctx.input(|i| i.time);
    if ctx.global_style().animation_time == 0.0 {
        ctx.data_mut(|d| d.insert_temp(id, Run { from: target, to: target, since: now }));
        return target;
    }
    let old = ctx.data(|d| d.get_temp::<Run>(id));
    let mut run = old.unwrap_or(Run { from: first, to: first, since: now });
    let place = |r: &Run| r.from + (r.to - r.from) * ease((now - r.since) as f32 / seconds);
    if run.to != target {
        run = Run { from: place(&run), to: target, since: now };
        ctx.data_mut(|d| d.insert_temp(id, run));
    } else if old.is_none() {
        ctx.data_mut(|d| d.insert_temp(id, run));
    }
    if run.from != run.to && now - run.since < seconds as f64 {
        ctx.request_repaint();
    }
    place(&run)
}

/// 1 while `on`, 0 otherwise, and in between on the way.
pub fn flag(ctx: &Context, id: Id, on: bool, seconds: f32) -> f32 {
    follow(ctx, id, on as u8 as f32, seconds)
}

pub fn hover(ui: &Ui, r: &Response) -> f32 {
    flag(ui.ctx(), r.id.with("hover"), r.hovered() || r.has_focus(), 0.16)
}

pub fn press(ui: &Ui, r: &Response) -> f32 {
    flag(ui.ctx(), r.id.with("press"), r.is_pointer_button_down_on(), 0.1)
}

/// Runs from 0 to 1 once, whenever `key` changes.
pub fn enter(ctx: &Context, id: Id, key: u64, seconds: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let last = ctx.data(|d| d.get_temp::<(u64, f64)>(id));
    let since = match last {
        Some((k, since)) if k == key => since,
        // Nothing arrives when the window opens.
        None => f64::MIN,
        _ => now,
    };
    if last.map(|l| l.0) != Some(key) {
        ctx.data_mut(|d| d.insert_temp(id, (key, since)));
    }
    if ctx.global_style().animation_time == 0.0 {
        return 1.0;
    }
    let t = ((now - since) as f32 / seconds).min(1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{RawInput, ViewportId};
    use std::time::Duration;

    /// Runs one frame and tells whether another one was asked for.
    fn frame(ctx: &Context, time: f64, f: impl FnMut(&mut Ui)) -> bool {
        let mut out = ctx.run_ui(RawInput { time: Some(time), ..Default::default() }, f);
        out.textures_delta.clear();
        out.viewport_output[&ViewportId::ROOT].repaint_delay == Duration::ZERO
    }

    #[test]
    fn arrives_and_then_rests() {
        let ctx = Context::default();
        let id = Id::unique("x");
        for i in 0..4 {
            frame(&ctx, i as f64 * 0.01, |_| {});
        }
        let mut v = 0.0;
        frame(&ctx, 1.0, |ui| v = follow(ui.ctx(), id, 0.0, 0.2));
        assert_eq!(v, 0.0);
        assert!(frame(&ctx, 1.1, |ui| v = follow(ui.ctx(), id, 10.0, 0.2)));
        assert!(frame(&ctx, 1.2, |ui| v = follow(ui.ctx(), id, 10.0, 0.2)));
        assert!(v > 5.0 && v < 10.0, "fast at first: {v}");
        for t in [1.4, 1.5, 1.6] {
            frame(&ctx, t, |ui| v = follow(ui.ctx(), id, 10.0, 0.2));
        }
        assert!(!frame(&ctx, 1.7, |ui| v = follow(ui.ctx(), id, 10.0, 0.2)), "nothing left to draw");
        assert_eq!(v, 10.0);
    }

    #[test]
    fn jumps_when_animations_are_off() {
        let ctx = Context::default();
        ctx.global_style_mut(|s| s.animation_time = 0.0);
        let id = Id::unique("x");
        for i in 0..4 {
            frame(&ctx, i as f64 * 0.01, |_| {});
        }
        let (mut v, mut e) = (0.0, 0.0);
        frame(&ctx, 1.0, |ui| (v, e) = (follow(ui.ctx(), id, 0.0, 0.2), enter(ui.ctx(), id.with(1), 1, 0.2)));
        frame(&ctx, 1.1, |ui| (v, e) = (follow(ui.ctx(), id, 10.0, 0.2), enter(ui.ctx(), id.with(1), 2, 0.2)));
        assert_eq!((v, e), (10.0, 1.0));
    }
}
