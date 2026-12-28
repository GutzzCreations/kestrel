//! The live preview: selecting, moving, resizing and cropping items on the canvas.

use crate::lang::t;
use super::{
    app::Studio,
    render::Live,
    skin::{self, Pane},
    theme::mix,
    widgets::{self, bold, regular},
};
use crate::model::{Item, Layout, SourceKind, Transform};
use egui::{
    Align2, Color32, CursorIcon, Key, PaintCallback, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;

const HANDLE: f32 = 5.0;

/// What a drag does: move, or pull an edge or corner given as -1, 0 or 1 on each axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    Move,
    Edge(i8, i8),
}

pub struct Drag {
    id: u64,
    grip: Grip,
    from: Pos2,
    start: Transform,
    kind: SourceKind,
    source: (f32, f32),
    moved: bool,
}

/// Width of the glass frame around the picture.
const FRAME: f32 = 9.0;
const GRIPS: [(i8, i8); 8] = [(-1, -1), (1, -1), (-1, 1), (1, 1), (0, -1), (0, 1), (-1, 0), (1, 0)];

/// Where the picture goes, as large as fits.
pub fn fitted(area: Rect, canvas: (u32, u32)) -> Rect {
    let canvas = vec2(canvas.0 as f32, canvas.1 as f32);
    let scale = ((area.width() - FRAME * 2.0) / canvas.x).min((area.height() - FRAME * 2.0) / canvas.y).max(0.01);
    Rect::from_center_size(area.center(), canvas * scale)
}

/// The scene on the air, only to look at.
pub fn program(ui: &mut Ui, s: &Studio, area: Rect) {
    let view = fitted(area, s.project.canvas);
    skin::pane(ui.painter(), &s.palette, view.expand(FRAME), Pane::Stage);
    ui.painter().rect_filled(view, 0.0, Color32::BLACK);
    ui.painter().add(PaintCallback { rect: view, callback: Arc::new(Live::Program) });
    let r = ui.interact(view, ui.scope_id().with("program"), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "On the air"));
}

pub fn show(ui: &mut Ui, s: &mut Studio, area: Rect) {
    let canvas = vec2(s.project.canvas.0 as f32, s.project.canvas.1 as f32);
    let view = fitted(area, s.project.canvas);
    let scale = view.width() / canvas.x;
    skin::pane(ui.painter(), &s.palette, view.expand(FRAME), Pane::Stage);
    let to_canvas = |p: Pos2| ((p - view.min) / scale).to_pos2();
    let c = s.palette;
    let signals = s.signals();
    let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let (selected_ink, hovered_ink, cropped_ink) =
        (color(signals.selected), color(signals.hovered), color(signals.cropped));

    ui.painter().rect_filled(view, 0.0, Color32::BLACK);
    ui.painter().add(PaintCallback { rect: view, callback: Arc::new(Live::Preview) });
    ui.painter().rect_stroke(view, 0.0, Stroke::new(1.0, c.border), StrokeKind::Outside);

    let r = ui.interact(area, ui.scope_id().with("preview"), Sense::click_and_drag());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Preview"));
    let pointer = ui.input(|i| i.pointer.latest_pos());

    // Finding what is under the pointer: the selected item's handles first, then items top down.
    let place = |s: &Studio, i: &Item| s.placement(i);
    let screen = |t: &Transform| {
        Rect::from_min_size(view.min + vec2(t.x, t.y) * scale, vec2(t.w, t.h) * scale)
    };
    let selected = s.selected.and_then(|id| s.project.scene().items.iter().find(|i| i.id == id)).cloned();
    let hit_at = |s: &Studio, p: Pos2| {
        if !area.expand(8.0).contains(p) {
            return None;
        }
        if let Some(i) = selected.as_ref().filter(|i| i.visible && !i.locked) {
            let rect = screen(&place(s, i));
            for (x, y) in GRIPS {
                if (p - grip_pos(rect, x, y)).abs().max_elem() <= HANDLE + 4.0 {
                    return Some((i.id, Grip::Edge(x, y)));
                }
            }
        }
        let under = |i: &&Item| i.visible && !i.locked && screen(&place(s, i)).contains(p);
        let items = &s.project.scene().items;
        selected.as_ref().filter(under).or_else(|| items.iter().rev().find(under)).map(|i| (i.id, Grip::Move))
    };
    let hit = pointer.and_then(|p| hit_at(s, p));
    let shown_grip = s.drag.as_ref().map(|d| d.grip).or(hit.filter(|_| r.hovered()).map(|h| h.1));
    if let Some(g) = shown_grip {
        ui.ctx().set_cursor_icon(match g {
            Grip::Move => CursorIcon::Move,
            Grip::Edge(0, _) => CursorIcon::ResizeVertical,
            Grip::Edge(_, 0) => CursorIcon::ResizeHorizontal,
            Grip::Edge(x, y) if x == y => CursorIcon::ResizeNwSe,
            Grip::Edge(..) => CursorIcon::ResizeNeSw,
        });
    }

    if r.clicked() || r.secondary_clicked() {
        // A click picks the topmost item, even when the current selection lies beneath it.
        let p = pointer.unwrap_or_default();
        let top = s.project.scene().items.iter().rev().find(|i| i.visible && !i.locked && screen(&place(s, i)).contains(p));
        s.selected = top.map(|i| i.id);
        ui.ctx().memory_mut(|m| m.stop_text_input());
    }
    if r.drag_started_by(egui::PointerButton::Primary)
        // A quick drag has already left the handle, so look at where the button went down.
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        && let Some((id, grip)) = hit_at(s, origin)
        && let Some(item) = s.project.scene().items.iter().find(|i| i.id == id).cloned()
        && let Some(source) = s.source_size(id)
    {
        s.selected = Some(id);
        let start = s.placement(&item);
        s.drag = Some(Drag { id, grip, from: to_canvas(origin), start, kind: item.kind, source, moved: false });
    }
    let mut guides = Vec::new();
    if let Some(mut d) = s.drag.take() {
        if let Some(p) = pointer.filter(|_| r.dragged()) {
            let delta = to_canvas(p) - d.from;
            if !d.moved && delta != Vec2::ZERO {
                d.moved = true;
                s.history.push(s.project.clone());
            }
            if d.moved {
                let (shift, alt, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt, i.modifiers.ctrl));
                let snapping = s.settings.ui.snapping != ctrl;
                let targets = if snapping { snap_targets(s, d.id, canvas) } else { Default::default() };
                let reach = s.settings.ui.snap_distance as f32 / scale;
                let mut kind = None;
                let t = match d.grip {
                    Grip::Move => {
                        let mut t = d.start;
                        (t.x, t.y) = (t.x + delta.x, t.y + delta.y);
                        let (sx, gx) = snap([t.x, t.x + t.w / 2.0, t.x + t.w], &targets.0, reach);
                        let (sy, gy) = snap([t.y, t.y + t.h / 2.0, t.y + t.h], &targets.1, reach);
                        guides.extend(gx.map(|x| (true, x)));
                        guides.extend(gy.map(|y| (false, y)));
                        (t.x, t.y) = (t.x + sx, t.y + sy);
                        t
                    }
                    Grip::Edge(x, y) => {
                        let mut delta = delta;
                        let ex = d.start.x + d.start.w * (x as f32 + 1.0) / 2.0 + delta.x;
                        let ey = d.start.y + d.start.h * (y as f32 + 1.0) / 2.0 + delta.y;
                        if x != 0 {
                            let (sx, g) = snap([ex; 3], &targets.0, reach);
                            delta.x += sx;
                            guides.extend(g.map(|v| (true, v)));
                        }
                        if y != 0 {
                            let (sy, g) = snap([ey; 3], &targets.1, reach);
                            delta.y += sy;
                            guides.extend(g.map(|v| (false, v)));
                        }
                        if let SourceKind::Text { size, .. } = &d.kind {
                            // Text grows by font size, so it stays sharp.
                            let mut t = resize(&d.start, (x, y), delta, true);
                            let factor = if x == 0 { t.h / d.start.h } else { t.w / d.start.w };
                            let mut k = d.kind.clone();
                            if let SourceKind::Text { size: new, .. } = &mut k {
                                *new = (size * factor).clamp(8.0, 800.0);
                            }
                            kind = Some(k);
                            (t.w, t.h) = (0.0, 0.0);
                            t
                        } else if alt {
                            crop(&d.start, (x, y), delta, d.source)
                        } else {
                            resize(&d.start, (x, y), delta, !shift)
                        }
                    }
                };
                if let Some(item) = s.project.item_mut(d.id) {
                    item.layout = Layout::Free;
                    item.transform = t;
                    if let Some(k) = kind {
                        item.kind = k;
                    }
                }
            }
            s.drag = Some(d);
        }
    }

    if r.contains_pointer() || s.selected.is_some() {
        keyboard(ui, s);
    }

    let p = ui.painter_at(area.expand(8.0));
    for (vertical, at) in guides {
        let line = Stroke::new(1.0, c.accent2);
        if vertical {
            p.vline(view.left() + at * scale, view.y_range(), line);
        } else {
            p.hline(view.x_range(), view.top() + at * scale, line);
        }
    }
    if s.drag.is_none()
        && let Some((id, _)) = hit.filter(|h| r.hovered() && Some(h.0) != s.selected)
        && let Some(i) = s.project.scene().items.iter().find(|i| i.id == id)
    {
        p.rect_stroke(screen(&place(s, i)), 0.0, Stroke::new(1.5, hovered_ink), StrokeKind::Inside);
    }
    if let Some(i) = s.selected.and_then(|id| s.project.scene().items.iter().find(|i| i.id == id && i.visible)) {
        let rect = screen(&place(s, i));
        p.rect_stroke(rect, 0.0, Stroke::new(1.5, selected_ink), StrokeKind::Middle);
        // Cropped sides stand out, so nobody wonders where the rest of the picture went.
        let t = place(s, i);
        let (left, right) = if t.flip_h { (t.crop_r, t.crop_l) } else { (t.crop_l, t.crop_r) };
        let (top, bottom) = if t.flip_v { (t.crop_b, t.crop_t) } else { (t.crop_t, t.crop_b) };
        let line = Stroke::new(3.0, cropped_ink);
        for (cropped, a, b) in [
            (left, rect.left_top(), rect.left_bottom()),
            (right, rect.right_top(), rect.right_bottom()),
            (top, rect.left_top(), rect.right_top()),
            (bottom, rect.left_bottom(), rect.right_bottom()),
        ] {
            if cropped > 0.0 {
                p.line_segment([a, b], line);
            }
        }
        if !i.locked {
            for (x, y) in GRIPS {
                let h = Rect::from_center_size(grip_pos(rect, x, y), Vec2::splat(HANDLE * 2.0));
                p.rect(h, 3.0, Color32::WHITE, Stroke::new(1.5, selected_ink), StrokeKind::Middle);
            }
        }
        if s.drag.as_ref().is_some_and(|d| d.moved) {
            let t = place(s, i);
            let label = format!("{:.0} x {:.0}   at {:.0}, {:.0}", t.w, t.h, t.x, t.y);
            let g = p.layout_no_wrap(crate::lang::t(&label).into_owned(), bold(12.0), Color32::WHITE);
            let at = pos2(rect.center().x, rect.bottom().min(view.bottom()) - 22.0);
            let chip = Rect::from_center_size(at, g.size() + vec2(16.0, 8.0));
            p.rect_filled(chip, 6.0, Color32::from_black_alpha(190));
            p.galley(chip.center() - g.size() / 2.0, g, Color32::WHITE);
        }
    }

    if s.project.scene().items.is_empty() {
        let at = view.center();
        widgets::icon(&p, at - vec2(0.0, 34.0), widgets::icons::ADD, 26.0, Color32::from_gray(190));
        p.text(at, Align2::CENTER_CENTER, t("This scene is empty"), bold(18.0), Color32::from_gray(235));
        let hint = "Add a game, screen, webcam or image from the Sources panel";
        p.text(at + vec2(0.0, 26.0), Align2::CENTER_CENTER, t(hint), regular(13.5), Color32::from_gray(170));
    }

    if s.settings.ui.show_stats {
        stats(ui, s, view);
    }

    widgets::pop(r.context_menu(|ui| match s.selected {
        Some(id) => super::panels::item_menu(ui, s, id),
        None => {
            ui.label(&*t("Click an item to select it"));
        }
    }));
}

/// What takes the place of the preview while it is turned off.
pub fn resting(ui: &mut Ui, s: &mut Studio, area: Rect) {
    let c = s.palette;
    s.drag = None;
    skin::pane(ui.painter(), &c, area, Pane::Stage);
    let at = area.center() - vec2(0.0, 40.0);
    widgets::icon(ui.painter(), at - vec2(0.0, 30.0), widgets::icons::HIDE, 26.0, c.muted);
    ui.painter().text(at, Align2::CENTER_CENTER, t("The preview is off"), bold(18.0), c.text);
    let hint = "Recordings are not affected";
    ui.painter().text(at + vec2(0.0, 24.0), Align2::CENTER_CENTER, t(hint), regular(13.5), c.muted);
    let button = Rect::from_center_size(at + vec2(0.0, 64.0), vec2(160.0, 36.0));
    let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
    ui.scope_builder(egui::UiBuilder::new().id_salt("preview on").max_rect(button).layout(layout), |ui| {
        if widgets::button(ui, &c, None, "Turn it on", widgets::Kind::Primary).clicked() {
            s.settings.ui.preview = true;
        }
    });
    if s.settings.ui.show_stats {
        stats(ui, s, area);
    }
}

/// Numbers in the corner of the preview.
fn stats(ui: &mut Ui, s: &mut Studio, area: Rect) {
    let usage = s.usage();
    let st = &s.stats;
    let count = |n: u64| if n == 0 { "none".to_string() } else { n.to_string() };
    let mut lines = vec![
        ("Processor", format!("{:.1} %", usage.cpu)),
        ("Memory", widgets::bytes(usage.memory)),
    ];
    if st.recording || s.settings.replay.enabled {
        lines.push(("Frames made", st.frames.to_string()));
        lines.push(("Lost, encoder busy", count(st.dropped)));
        lines.push(("Repeated, drawn late", count(st.late)));
    }
    if let Some(l) = &st.stream {
        lines.push(("Stream", format!("{:.1} of {:.1} Mbps", l.kbps as f32 / 1000.0, l.target_kbps as f32 / 1000.0)));
        lines.push(("Lost, slow connection", count(l.dropped)));
        lines.push(("Connection behind", format!("{} ms", l.behind_ms)));
    }
    if let Some(free) = st.free_space {
        lines.push(("Free space", widgets::bytes(free)));
    }
    let size = vec2(210.0, lines.len() as f32 * 18.0 + 14.0);
    let r = Rect::from_min_size(area.left_top() + vec2(10.0, 10.0), size);
    let p = ui.painter_at(area);
    p.rect_filled(r, 8.0, Color32::from_black_alpha(190));
    let quiet = mix(Color32::WHITE, Color32::BLACK, 0.25);
    for (i, (name, value)) in lines.into_iter().enumerate() {
        let y = r.top() + 16.0 + i as f32 * 18.0;
        p.text(pos2(r.left() + 10.0, y), Align2::LEFT_CENTER, crate::lang::t(name), regular(12.5), quiet);
        p.text(pos2(r.right() - 10.0, y), Align2::RIGHT_CENTER, value, bold(12.5), Color32::WHITE);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

fn grip_pos(r: Rect, x: i8, y: i8) -> Pos2 {
    r.center() + vec2(x as f32, y as f32) * r.size() / 2.0
}

fn keyboard(ui: &Ui, s: &mut Studio) {
    if ui.ctx().egui_wants_keyboard_input() || s.editor.is_some() {
        return;
    }
    let Some(id) = s.selected else { return };
    let (nudge, delete, copy, escape) = ui.input(|i| {
        let step = if i.modifiers.shift { 10.0 } else { 1.0 };
        let axis = |neg, pos| (i.key_pressed(pos) as i32 - i.key_pressed(neg) as i32) as f32 * step;
        (
            vec2(axis(Key::ArrowLeft, Key::ArrowRight), axis(Key::ArrowUp, Key::ArrowDown)),
            i.key_pressed(Key::Delete),
            i.modifiers.ctrl && i.key_pressed(Key::D),
            i.key_pressed(Key::Escape),
        )
    });
    if delete {
        s.remove_item(id);
    } else if copy {
        s.duplicate_item(id);
    } else if escape {
        s.selected = None;
    } else if nudge != Vec2::ZERO && s.source_size(id).is_some() {
        s.adjust(id, |t| (t.x, t.y) = (t.x + nudge.x, t.y + nudge.y));
    }
}

/// Lines worth snapping to on each axis: canvas edges and center, and other items' edges.
fn snap_targets(s: &Studio, id: u64, canvas: Vec2) -> (Vec<f32>, Vec<f32>) {
    let (mut x, mut y) = (Vec::new(), Vec::new());
    let u = &s.settings.ui;
    if u.snap_edges {
        x.extend([0.0, canvas.x]);
        y.extend([0.0, canvas.y]);
    }
    if u.snap_center {
        x.push(canvas.x / 2.0);
        y.push(canvas.y / 2.0);
    }
    for i in s.project.scene().items.iter().filter(|i| u.snap_sources && i.visible && i.id != id) {
        let t = s.placement(i);
        x.extend([t.x, t.x + t.w]);
        y.extend([t.y, t.y + t.h]);
    }
    (x, y)
}

/// The smallest shift that puts one of `points` on a target within reach, and that target.
fn snap(points: [f32; 3], targets: &[f32], reach: f32) -> (f32, Option<f32>) {
    let best = points
        .iter()
        .flat_map(|p| targets.iter().map(move |t| (t - p, *t)))
        .filter(|(d, _)| d.abs() <= reach)
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
    best.map_or((0.0, None), |(d, t)| (d, Some(t)))
}

/// Pulls an edge or corner. Corners keep the shape when `keep` is set.
fn resize(t: &Transform, (x, y): (i8, i8), delta: Vec2, keep: bool) -> Transform {
    const MIN: f32 = 8.0;
    let mut w = (t.w + delta.x * x as f32).max(MIN);
    let mut h = (t.h + delta.y * y as f32).max(MIN);
    if keep && x != 0 && y != 0 {
        let scale = (w / t.w).max(h / t.h).max(MIN / t.w.min(t.h));
        (w, h) = (t.w * scale, t.h * scale);
    }
    let mut out = Transform { w, h, ..*t };
    // The opposite side stays where it was.
    if x < 0 {
        out.x = t.x + t.w - w;
    }
    if y < 0 {
        out.y = t.y + t.h - h;
    }
    out
}

/// Pulls an edge over the picture, hiding part of the source instead of scaling it.
fn crop(t: &Transform, (x, y): (i8, i8), delta: Vec2, source: (f32, f32)) -> Transform {
    let mut out = *t;
    // Source pixels per canvas pixel.
    let kx = (source.0 - t.crop_l - t.crop_r) / t.w;
    let ky = (source.1 - t.crop_t - t.crop_b) / t.h;
    // Returns how far the edge may move inward, in canvas pixels.
    let limit = |inward: f32, cropped: f32, length: f32, k: f32| inward.clamp(-cropped / k, (length - 8.0).max(0.0));
    if x != 0 {
        // A mirrored picture has its right source edge on the left.
        let left = (x < 0) != t.flip_h;
        let edge = if left { &mut out.crop_l } else { &mut out.crop_r };
        let d = limit(-delta.x * x as f32, *edge, t.w, kx);
        *edge += d * kx;
        out.w -= d;
        if x < 0 {
            out.x += d;
        }
    }
    if y != 0 {
        let top = (y < 0) != t.flip_v;
        let edge = if top { &mut out.crop_t } else { &mut out.crop_b };
        let d = limit(-delta.y * y as f32, *edge, t.h, ky);
        *edge += d * ky;
        out.h -= d;
        if y < 0 {
            out.y += d;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transform = Transform {
        x: 100.0,
        y: 100.0,
        w: 400.0,
        h: 200.0,
        crop_l: 0.0,
        crop_t: 0.0,
        crop_r: 0.0,
        crop_b: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
    };

    #[test]
    fn corner_keeps_shape_and_opposite_corner() {
        let r = resize(&T, (-1, -1), vec2(-200.0, 0.0), true);
        assert_eq!((r.w, r.h), (600.0, 300.0));
        assert_eq!((r.x + r.w, r.y + r.h), (500.0, 300.0));
        let r = resize(&T, (1, 1), vec2(-9000.0, -9000.0), true);
        assert!(r.w >= 8.0 && r.h >= 8.0 && (r.w / r.h - 2.0).abs() < 0.01);
    }

    #[test]
    fn free_resize_moves_one_side() {
        let r = resize(&T, (1, 0), vec2(50.0, 999.0), true);
        assert_eq!((r.x, r.y, r.w, r.h), (100.0, 100.0, 450.0, 200.0));
        let r = resize(&T, (1, 1), vec2(50.0, 0.0), false);
        assert_eq!((r.w, r.h), (450.0, 200.0));
    }

    #[test]
    fn crop_hides_source_pixels_and_stops_at_the_edge() {
        // The source is twice as large as shown.
        let r = crop(&T, (-1, 0), vec2(100.0, 0.0), (800.0, 400.0));
        assert_eq!((r.crop_l, r.x, r.w), (200.0, 200.0, 300.0));
        let back = crop(&r, (-1, 0), vec2(-500.0, 0.0), (800.0, 400.0));
        assert_eq!((back.crop_l, back.x, back.w), (0.0, 100.0, 400.0));
        let flipped = Transform { flip_h: true, ..T };
        let r = crop(&flipped, (-1, 0), vec2(100.0, 0.0), (800.0, 400.0));
        assert_eq!((r.crop_l, r.crop_r), (0.0, 200.0));
    }

    #[test]
    fn snapping_picks_the_nearest_line() {
        assert_eq!(snap([3.0, 50.0, 98.0], &[0.0, 100.0], 5.0), (2.0, Some(100.0)));
        assert_eq!(snap([30.0, 50.0, 70.0], &[0.0, 100.0], 5.0), (0.0, None));
    }
}
