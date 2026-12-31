//! Controls drawn in the app's own style.

use crate::lang::t;
use super::{
    aero, art,
    glyphs::Glyph,
    motion,
    skin::{self, Pane},
    theme::{Palette, Skin, fade, hex, mix},
};
use egui::{
    Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, Role, pos2, vec2,
};

/// The signs on buttons, by what they mean here.
pub mod icons {
    use super::Glyph;
    pub const SETTINGS: Glyph = Glyph::Settings;
    pub const ADD: Glyph = Glyph::Add;
    pub const SHOW: Glyph = Glyph::Show;
    pub const HIDE: Glyph = Glyph::Hide;
    pub const LOCK: Glyph = Glyph::Lock;
    pub const UNLOCK: Glyph = Glyph::Unlock;
    pub const UNDO: Glyph = Glyph::Undo;
    pub const REDO: Glyph = Glyph::Redo;
    pub const FOLDER: Glyph = Glyph::Folder;
    pub const MIC: Glyph = Glyph::Mic;
    pub const MIC_OFF: Glyph = Glyph::MicOff;
    pub const VOLUME: Glyph = Glyph::Volume;
    pub const MUTE: Glyph = Glyph::Mute;
    pub const PAUSE: Glyph = Glyph::Pause;
    pub const PLAY: Glyph = Glyph::Play;
    pub const REPLAY: Glyph = Glyph::Replay;
    pub const CHECK: Glyph = Glyph::Check;
    pub const CLOSE: Glyph = Glyph::Close;
    pub const WARNING: Glyph = Glyph::Warning;
    pub const INFO: Glyph = Glyph::Info;
    pub const KEYBOARD: Glyph = Glyph::Keyboard;
    pub const REFRESH: Glyph = Glyph::Refresh;
    pub const SEARCH: Glyph = Glyph::Search;
    pub const CAMERA: Glyph = Glyph::Camera;
    pub const FLAG: Glyph = Glyph::Flag;
    pub const SPLIT: Glyph = Glyph::Split;
    pub const LIVE: Glyph = Glyph::Live;
    pub const STUDIO_MODE: Glyph = Glyph::StudioMode;
    pub const SWITCH: Glyph = Glyph::Switch;
    pub const GLOBE: Glyph = Glyph::Globe;
    pub const STATS: Glyph = Glyph::Stats;
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn icon(p: &Painter, center: Pos2, glyph: Glyph, size: f32, color: Color32) {
    art::sign(p, center, glyph, size, color);
}

/// Text cut to fit, with an ellipsis.
pub fn elided(p: &Painter, pos: Pos2, text: &str, font: FontId, color: Color32, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    let g = p.layout_job(job);
    p.galley(pos2(pos.x, pos.y - g.size().y / 2.0), g, color);
}

/// Two-color diagonal gradient.
pub fn gradient(p: &Painter, r: Rect, a: Color32, b: Color32) {
    let mid = mix(a, b, 0.5);
    let mut m = Mesh::default();
    for (pos, c) in [(r.left_top(), a), (r.right_top(), mid), (r.right_bottom(), b), (r.left_bottom(), mid)] {
        m.colored_vertex(pos, c);
    }
    m.add_triangle(0, 1, 3);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
}

fn focus_ring(ui: &Ui, c: &Palette, r: &Response, rect: Rect, radius: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(1.5, c.accent), StrokeKind::Outside);
    }
}

fn hover(ui: &Ui, r: &Response) -> f32 {
    if ui.is_enabled() { motion::hover(ui, r) } else { 0.0 }
}

/// A square button showing one glyph.
pub fn icon_button(ui: &mut Ui, c: &Palette, glyph: Glyph, tip: &str, on: bool) -> Response {
    glyph_button(ui, c, glyph, tip, on, 30.0)
}

pub fn small_icon(ui: &mut Ui, c: &Palette, glyph: Glyph, tip: &str, on: bool) -> Response {
    glyph_button(ui, c, glyph, tip, on, 26.0)
}

fn glyph_button(ui: &mut Ui, c: &Palette, glyph: Glyph, tip: &str, on: bool, size: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let tip = &*t(tip);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tip));
    let (h, press) = (hover(ui, &r), motion::press(ui, &r));
    let radius = c.look.button.min(8.0);
    let filled = matches!(c.look.skin, Skin::Seven | Skin::Dash | Skin::Crt);
    if on && filled {
        skin::chosen(ui.painter(), c, rect.shrink(1.0), radius, h, 1.0);
    } else if on {
        skin::row(ui.painter(), c, rect.shrink(1.0), h, 0.8);
    } else if h > 0.0 {
        skin::button(ui.painter(), c, rect.shrink(1.0), radius, h, press, h);
    }
    let color = if !ui.is_enabled() {
        fade(c.muted, 0.45)
    } else if on {
        if filled { skin::chosen_ink(c) } else { c.accent_text() }
    } else {
        // A light button face under the pointer calls for the theme's own ink.
        let over = if c.look.skin == Skin::Dash { skin::current(ui.ctx()).text } else { c.text };
        mix(c.muted, over, h)
    };
    icon(ui.painter(), rect.center() + vec2(0.0, press * 0.8), glyph, size * 0.52, color);
    focus_ring(ui, c, &r, rect, 8.0);

    r.on_hover_text(tip)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
}

pub fn button(ui: &mut Ui, c: &Palette, glyph: Option<Glyph>, text: &str, kind: Kind) -> Response {
    push_button(ui, c, glyph, false, text, kind)
}

/// A button that answers a dialog. The Xbox 360 marks these with the buttons of its controller.
pub fn answer(ui: &mut Ui, c: &Palette, text: &str, kind: Kind) -> Response {
    push_button(ui, c, None, c.look.skin == Skin::Dash, text, kind)
}

fn push_button(ui: &mut Ui, c: &Palette, glyph: Option<Glyph>, gem: bool, text: &str, kind: Kind) -> Response {
    let primary = kind == Kind::Primary;
    let ink = if primary { skin::chosen_ink(c) } else { c.text };
    let ink = if ui.is_enabled() { ink } else { fade(ink, 0.45) };
    let text = &*t(text);
    let label = ui.painter().layout_no_wrap(text.to_string(), bold(13.5), ink);
    let glyph_width = if glyph.is_some() || gem { 22.0 } else { 0.0 };
    let size = vec2(label.size().x + glyph_width + 32.0, 34.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let (h, press) = (hover(ui, &r), motion::press(ui, &r));
    let alpha = if ui.is_enabled() { 1.0 } else { 0.5 };
    let radius = c.look.button.min(17.0);
    if primary {
        skin::strong(ui.painter(), c, rect, radius, c.accent, h, press, alpha);
    } else {
        skin::button(ui.painter(), c, rect, radius, h, press, alpha);
    }
    let sink = vec2(0.0, press);
    let x = rect.left() + 16.0;
    let at = pos2(x + 6.0, rect.center().y) + sink;
    if gem {
        let (letter, color) = if primary { ("A", hex(0x5fb011)) } else { ("B", hex(0xd4271e)) };
        skin::gem(ui.painter(), at, 9.0, letter, color);
    } else if let Some(g) = glyph {
        icon(ui.painter(), at, g, 15.0, ink);
    }
    ui.painter().galley(pos2(x + glyph_width, rect.center().y - label.size().y / 2.0) + sink, label, ink);
    focus_ring(ui, c, &r, rect, radius);
    r
}

pub fn toggle(ui: &mut Ui, c: &Palette, on: &mut bool, name: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, name));
    let t = motion::flag(ui.ctx(), r.id, *on, 0.18);
    let dim = if ui.is_enabled() { 1.0 } else { 0.45 };
    let (h, press) = (hover(ui, &r), motion::press(ui, &r));
    let p = ui.painter();
    if c.look.skin == Skin::Seven {
        // Windows 7 had no switches. A checkbox was a checkbox.
        let side = Rect::from_center_size(rect.right_center() - vec2(12.0, 0.0), Vec2::splat(18.0));
        let edge = mix(hex(0x8e8f8f), hex(0x3c7fb1), h.max(press));
        p.rect(side, 0.0, fade(hex(0xf4f4f4), dim), Stroke::new(1.0, fade(edge, dim)), StrokeKind::Inside);
        let well = side.shrink(2.5);
        aero::rounded(p, well, 0.0, &[(0.0, fade(mix(hex(0xcbcfd5), hex(0xb1dff8), h), dim)), (1.0, fade(mix(hex(0xf6f6f6), hex(0xe9f7fe), h), dim))]);
        p.rect_stroke(well, 0.0, Stroke::new(1.0, fade(mix(hex(0xaeb3b9), hex(0x79c6f9), h), dim)), StrokeKind::Inside);
        if t > 0.0 {
            let at = |x: f32, y: f32| side.center() + vec2(x, y);
            let line = Stroke::new(2.4, fade(hex(0x21407c), dim * t));
            p.line(vec![at(-4.6, 0.2), at(-1.4, 3.6), at(-1.4, 3.6) + (at(5.0, -4.4) - at(-1.4, 3.6)) * t], line);
        }
        focus_ring(ui, c, &r, side, 2.0);
        return r;
    }
    let radius = if c.look.skin == Skin::Crt { 0.0 } else { 12.0 };
    skin::groove(p, c, rect, radius, dim);
    if t > 0.0 {
        skin::filled(p, c, rect, radius, dim * t);
    }
    let knob = pos2(egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t), rect.center().y);
    skin::thumb(p, c, knob, 9.0, h, press, dim);
    focus_ring(ui, c, &r, rect, 12.0);
    r
}

/// A row of choices where one is always selected.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, c: &Palette, value: &mut T, options: &[(T, &str)]) -> bool {
    let font = bold(13.0);
    let ink = c.text;
    let labels: Vec<_> =
        options.iter().map(|o| ui.painter().layout_no_wrap(t(o.1).into_owned(), font.clone(), ink)).collect();
    let widths: Vec<f32> = labels.iter().map(|l| l.size().x + 24.0).collect();
    let (rect, base) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6.0, 32.0), Sense::hover());
    let dim = if ui.is_enabled() { 1.0 } else { 0.45 };
    skin::groove(ui.painter(), c, rect, c.look.button.min(16.0), dim);
    let mut changed = false;
    let mut x = rect.left() + 3.0;
    let mut cells = Vec::new();
    for w in &widths {
        cells.push(Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*w, 26.0)));
        x += w;
    }
    // The highlight glides between choices.
    if let Some(i) = options.iter().position(|o| o.0 == *value) {
        let left = motion::follow(ui.ctx(), base.id.with("x"), cells[i].left() - rect.left(), 0.22);
        let width = motion::follow(ui.ctx(), base.id.with("w"), widths[i], 0.22);
        let pill = Rect::from_min_size(pos2(rect.left() + left, cells[i].top()), vec2(width, 26.0));
        skin::chosen(ui.painter(), c, pill, c.look.button.min(13.0), 0.0, dim);
    }
    for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
        let r = ui.interact(*cell, base.id.with(i), Sense::click());
        let selected = options[i].0 == *value;
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, options[i].1));
        if r.clicked() && !selected {
            *value = options[i].0;
            changed = true;
        }
        let color = if !ui.is_enabled() { c.text } else if selected { skin::chosen_ink(c) } else { mix(c.muted, c.text, hover(ui, &r)) };
        let pos = cell.center() - label.size() / 2.0;
        ui.painter().galley_with_override_text_color(pos, label, fade(color, dim));
        focus_ring(ui, c, &r, *cell, 13.0);
    }
    changed
}

/// A glossy slider that fills its width. Double-click restores `reset`.
pub fn slider(ui: &mut Ui, c: &Palette, value: &mut f32, range: (f32, f32), reset: f32, width: f32) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let (x0, x1) = (rect.left() + 7.0, rect.right() - 7.0);
    let before = *value;
    if r.double_clicked() {
        *value = reset;
    } else if let Some(p) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on()) {
        *value = egui::remap_clamp(p.x, x0..=x1, range.0..=range.1);
    }
    if r.has_focus() {
        let step = (range.1 - range.0) / 72.0;
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowRight) {
                *value += step;
            }
            if i.key_pressed(egui::Key::ArrowLeft) {
                *value -= step;
            }
        });
        *value = value.clamp(range.0, range.1);
    }
    if *value != before {
        r.mark_changed();
    }
    let x = egui::remap_clamp(*value, range.0..=range.1, x0..=x1);
    let y = rect.center().y;
    let line = |a: f32, b: f32| Rect::from_min_max(pos2(a - 3.0, y - 4.0), pos2(b + 3.0, y + 4.0));
    let dim = if ui.is_enabled() { 1.0 } else { 0.45 };
    skin::groove(ui.painter(), c, line(x0, x1), 4.0, dim);
    skin::filled(ui.painter(), c, line(x0, x), 4.0, dim);
    skin::thumb(ui.painter(), c, pos2(x, y), 8.0, hover(ui, &r), motion::press(ui, &r), dim);
    focus_ring(ui, c, &r, rect, 6.0);
    r
}

/// A titled panel. `header` places buttons right to left; `body` gets the rest.
pub fn card(
    ui: &mut Ui,
    c: &Palette,
    rect: Rect,
    title: &str,
    header: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui),
) {
    card_with(ui, c, rect, title, &mut (), |ui, _| header(ui), |ui, _| body(ui));
}

/// The same, for a header and a body that both change something.
pub fn card_with<S>(
    ui: &mut Ui,
    c: &Palette,
    rect: Rect,
    title: &str,
    state: &mut S,
    header: impl FnOnce(&mut Ui, &mut S),
    body: impl FnOnce(&mut Ui, &mut S),
) {
    panel(ui.painter(), c, rect);
    let top = Rect::from_min_size(rect.min + vec2(14.0, 3.0), vec2(rect.width() - 20.0, 32.0));
    skin::heading(ui.painter(), c, top.left_center(), &t(title), 14.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.scope_builder(UiBuilder::new().id_salt((title, "header")).max_rect(top).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        header(ui, state);
    });
    let inner = Rect::from_min_max(pos2(rect.left() + 8.0, top.bottom() + 9.0), rect.max - vec2(8.0, 8.0));
    ui.scope_builder(UiBuilder::new().id_salt((title, "body")).max_rect(inner), |ui| {
        ui.shrink_clip_rect(inner);
        body(ui, state);
    });
}

pub fn panel(p: &Painter, c: &Palette, rect: Rect) {
    skin::pane(p, c, rect, Pane::Titled);
}

/// A search over settings pages in progress on this thread.
#[derive(Default)]
struct Search {
    words: Vec<String>,
    section: String,
    sections: usize,
    found: usize,
}

thread_local! {
    static SEARCH: std::cell::RefCell<Option<Search>> = const { std::cell::RefCell::new(None) };
}

/// Runs `pages`, showing only rows that match every word. Returns how many did.
pub fn search(query: &str, pages: impl FnOnce()) -> usize {
    let words = query.to_lowercase().split_whitespace().map(str::to_string).collect();
    SEARCH.set(Some(Search { words, ..Default::default() }));
    pages();
    SEARCH.take().map_or(0, |s| s.found)
}

/// Whether pages are being searched. Anything that is not a row should then stay away.
pub fn searching() -> bool {
    SEARCH.with_borrow(|s| s.is_some())
}

/// Small print under the rows.
pub fn note(ui: &mut Ui, c: &Palette, text: &str) {
    if !searching() {
        ui.label(egui::RichText::new(t(text)).size(12.5).color(c.muted));
        ui.add_space(6.0);
    }
}

/// A small choice that is on or off by itself.
pub fn chip(ui: &mut Ui, c: &Palette, text: &str, on: bool) -> Response {
    let ink = if on { skin::chosen_ink(c) } else { c.text };
    let dim = if ui.is_enabled() { 1.0 } else { 0.45 };
    let text = &*t(text);
    let label = ui.painter().layout_no_wrap(text.to_string(), bold(12.5), fade(ink, dim));
    let (rect, r) = ui.allocate_exact_size(vec2(label.size().x + 22.0, 26.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), on, text));
    let (h, radius) = (hover(ui, &r), c.look.button.min(13.0));
    if on {
        skin::chosen(ui.painter(), c, rect, radius, h, dim);
    } else {
        skin::button(ui.painter(), c, rect, radius, h, motion::press(ui, &r), dim);
    }
    ui.painter().galley(rect.center() - label.size() / 2.0, label, ink);
    focus_ring(ui, c, &r, rect, radius);
    r
}

/// A labeled line in a settings page.
pub fn row(ui: &mut Ui, c: &Palette, title: &str, about: &str, control: impl FnOnce(&mut Ui)) {
    row_also(ui, c, title, about, "", control);
}

/// A row that search also finds by other words, such as the technical names.
pub fn row_also(ui: &mut Ui, c: &Palette, title: &str, about: &str, words: &str, control: impl FnOnce(&mut Ui)) {
    let hidden = SEARCH.with_borrow_mut(|s| {
        let Some(s) = s else { return false };
        let text = format!("{} {title} {about} {words} {} {}", s.section, t(title), t(about)).to_lowercase();
        let hit = s.words.iter().all(|w| text.contains(w));
        s.found += hit as usize;
        !hit
    });
    if hidden {
        return;
    }
    ui.horizontal(|ui| {
        let width = (ui.available_width() * 0.5).max(180.0);
        ui.allocate_ui_with_layout(vec2(width, 44.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 2.0;
            // As tall as a row with two lines, so the control lines up with the title.
            ui.set_min_height(38.0);
            if about.is_empty() {
                ui.add_space(7.5);
            }
            ui.label(egui::RichText::new(t(title)).font(bold(14.0)));
            if !about.is_empty() {
                ui.label(egui::RichText::new(t(about)).size(12.5).color(c.muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    ui.add_space(6.0);
}

pub fn section(ui: &mut Ui, c: &Palette, title: &str, body: impl FnOnce(&mut Ui)) {
    let started = SEARCH.with_borrow_mut(|s| {
        s.as_mut().map(|s| {
            s.section = title.into();
            s.sections += 1;
            (s.sections, s.found)
        })
    });
    // The glass goes behind content whose height is known only afterwards.
    let back = ui.painter().add(Shape::Noop);
    let heading = ui.painter().add(Shape::Noop);
    let layer = ui.painter().clone();
    let space = ui.available_rect_before_wrap();
    let mut inner = ui.new_child(
        UiBuilder::new()
            .id_salt((title, started.map(|s| s.0)))
            .max_rect(Rect::from_min_max(space.min + vec2(20.0, 8.0), space.max - vec2(20.0, 0.0))),
    );
    inner.set_width(inner.available_width());
    let text = layer.layout_no_wrap(skin::title(c, &t(title)), skin::title_font(c, 14.5), skin::title_ink(c));
    let (line, _) = inner.allocate_exact_size(vec2(text.size().x, 21.0), Sense::hover());
    inner.add_space(14.0);
    body(&mut inner);
    if started.is_some_and(|s| SEARCH.with_borrow(|now| now.as_ref().is_some_and(|n| n.found == s.1))) {
        // Nothing in here matched, so leave no trace.
        return;
    }
    let rect = Rect::from_min_max(space.min, pos2(space.right(), inner.min_rect().bottom() + 16.0));
    ui.advance_cursor_after_rect(rect);
    layer.set(heading, egui::epaint::TextShape::new(line.min, text, c.text));
    layer.set(back, Shape::Vec(skin::pane_shapes(layer.pixels_per_point(), c, rect, Pane::Titled)));
    ui.add_space(14.0);
}

/// A dialog in front of everything else.
pub fn modal<R>(ctx: &egui::Context, name: &str, body: impl FnOnce(&mut Ui) -> R) -> egui::ModalResponse<R> {
    let c = skin::current(ctx);
    let glass = c.look.skin == Skin::Seven;
    let margin = 24.0;
    let frame = if glass { egui::Frame::new().inner_margin(margin) } else { egui::Frame::popup(&ctx.global_style()).inner_margin(20.0) };
    let id = egui::Id::unique(name);
    let r = egui::Modal::new(id).frame(frame).show(ctx, |ui| {
        let back = ui.painter().add(Shape::Noop);
        let r = body(ui);
        if glass {
            // Dialogs are windows, and windows have a glass frame.
            let shapes = skin::pane_shapes(ui.painter().pixels_per_point(), &c, ui.min_rect().expand(margin), Pane::Box);
            ui.painter().set(back, Shape::Vec(shapes));
        }
        r
    });
    grow(ctx, id, &r.response, r.response.rect.center());
    r
}

/// Lets something that just opened grow from `from` to its full size.
pub fn grow(ctx: &egui::Context, id: egui::Id, r: &Response, from: Pos2) {
    // A frame without it means it was closed in between.
    let frame = ctx.cumulative_frame_nr();
    let (opened, seen) = ctx.data(|d| d.get_temp::<(u64, u64)>(id.with("opened"))).unwrap_or((frame, frame));
    let opened = if frame > seen + 1 { frame } else { opened };
    ctx.data_mut(|d| d.insert_temp(id.with("opened"), (opened, frame)));
    let t = motion::follow_from(ctx, id.with(("grow", opened)), 0.0, 1.0, 0.18);
    if t < 1.0 {
        let scale = 0.94 + 0.06 * t;
        let mut move_ = egui::emath::TSTransform::from_scaling(scale);
        move_.translation = from.to_vec2() * (1.0 - scale);
        ctx.transform_layer_shapes(r.layer_id, move_);
    }
}

/// Lets a menu or a pop-up grow from where it was opened.
pub fn pop<T>(menu: Option<egui::InnerResponse<T>>) {
    if let Some(m) = menu {
        grow(&m.response.ctx, m.response.id, &m.response, m.response.rect.left_top());
    }
}

/// Makes a menu ready for its lines.
pub fn menu_space(ui: &mut Ui, width: f32) {
    ui.set_min_width(width);
    ui.spacing_mut().item_spacing.y = 0.0;
}

/// One line of a menu, with room for a picture at its left.
pub fn menu_item(ui: &mut Ui, glyph: Option<Glyph>, text: &str) -> bool {
    let c = skin::current(ui.ctx());
    let text = &*t(text);
    let ink = if ui.is_enabled() { c.text } else { fade(c.muted, 0.6) };
    let label = ui.painter().layout_no_wrap(text.to_string(), regular(13.5), ink);
    let width = (label.size().x + 56.0).max(ui.available_width().min(260.0));
    let (rect, r) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let h = hover(ui, &r);
    if c.look.skin == Skin::Seven {
        // The groove between pictures and words.
        let x = rect.left() + 30.0;
        ui.painter().vline(x, rect.y_range(), Stroke::new(1.0, hex(0xe2e3e3)));
        ui.painter().vline(x + 1.0, rect.y_range(), Stroke::new(1.0, Color32::WHITE));
    }
    let c2 = skin::menu_row(ui.painter(), &c, rect, h);
    if let Some(g) = glyph {
        icon(ui.painter(), rect.left_center() + vec2(16.0, 0.0), g, 14.0, if ui.is_enabled() { mix(c2.muted, c2.text, h) } else { ink });
    }
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 38.0, rect.center().y - label.size().y / 2.0), label, if ui.is_enabled() { c2.text } else { ink });
    r.clicked()
}

/// A drop-down list whose button matches the other buttons.
pub fn combo<R>(list: egui::ComboBox, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>> {
    let c = skin::current(ui.ctx());
    let back = ui.painter().add(Shape::Noop);
    let arrow = list.icon(move |ui: &Ui, rect: Rect, _: &egui::style::WidgetVisuals, open: bool| {
        let turn = motion::flag(ui.ctx(), ui.scope_id().with("arrow"), open, 0.16);
        icon(ui.painter(), rect.center() + vec2(0.0, turn), Glyph::Chevron, 11.0, c.muted);
    });
    let old = ui.visuals().widgets.clone();
    let w = &mut ui.visuals_mut().widgets;
    for v in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        (v.weak_bg_fill, v.bg_fill, v.bg_stroke) = (Color32::TRANSPARENT, Color32::TRANSPARENT, Stroke::NONE);
    }
    let r = arrow.show_ui(ui, |ui| {
        ui.visuals_mut().widgets = old.clone();
        body(ui)
    });
    ui.visuals_mut().widgets = old;
    let (h, press) = (hover(ui, &r.response), motion::press(ui, &r.response));
    let alpha = if ui.is_enabled() { 1.0 } else { 0.5 };
    let shapes = skin::button_shapes(ui.painter().pixels_per_point(), &c, r.response.rect, c.look.button.min(8.0), h, press, alpha);
    ui.painter().set(back, Shape::Vec(shapes));
    r
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn bytes(b: u64) -> String {
    let b = b as f64;
    match b {
        _ if b < 1e6 => format!("{:.0} KB", b / 1e3),
        _ if b < 1e9 => format!("{:.0} MB", b / 1e6),
        _ if b < 1e12 => format!("{:.1} GB", b / 1e9),
        _ => format!("{:.1} TB", b / 1e12),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(clock(3725.9), "01:02:05");
        assert_eq!(clock(-1.0), "00:00:00");
        assert_eq!(bytes(1_234_000), "1 MB");
        assert_eq!(bytes(43_200_000_000), "43.2 GB");
    }
}
