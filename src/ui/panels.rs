//! The dock under the preview: scenes, sources, mixer and recording controls.

use crate::lang::t;
use super::{
    art::{self, Hue, Icon},
    app::{Page, Studio},
    editor::Editor,
    glyphs::Glyph,
    motion,
    render::Live,
    skin::{self, Pane},
    theme::{Palette, Skin, fade, mix},
    widgets::{self, bold, bytes, clock, elided, icon, icon_button, icons, regular},
};
use crate::{
    capture::Status,
    engine::Command,
    hotkeys::Action,
    model::{AudioChannel, CHANNEL_NAMES, CHANNELS, Layout, Rate, SourceKind, Talk},
};
use egui::{
    Align2, Color32, Key, PaintCallback, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo,
    Role, pos2, vec2,
};
use std::sync::Arc;

pub struct Rename {
    pub id: u64,
    pub text: String,
    pub focused: bool,
}

pub fn kind_icon(k: &SourceKind) -> Icon {
    match k {
        SourceKind::Game => Icon::Game,
        SourceKind::Window { .. } => Icon::Window,
        SourceKind::Screen { .. } => Icon::Screen,
        SourceKind::Webcam { .. } => Icon::Webcam,
        SourceKind::Browser { .. } => Icon::Globe,
        SourceKind::Image { .. } => Icon::Image,
        SourceKind::Text { .. } => Icon::Text,
        SourceKind::Color { .. } => Icon::Color,
    }
}

pub fn kind_hue(k: &SourceKind) -> Hue {
    match k {
        SourceKind::Game => Hue::Green,
        SourceKind::Window { .. } => Hue::Blue,
        SourceKind::Screen { .. } => Hue::Teal,
        SourceKind::Webcam { .. } => Hue::Purple,
        SourceKind::Browser { .. } => Hue::Blue,
        SourceKind::Image { .. } => Hue::Orange,
        SourceKind::Text { .. } => Hue::Steel,
        SourceKind::Color { .. } => Hue::Pink,
    }
}

/// Draws an inline name editor. Returns the new name once it is confirmed.
fn rename_field(ui: &mut Ui, rename: &mut Option<Rename>, rect: Rect) -> Option<String> {
    let r = rename.as_mut()?;
    let field = ui.put(rect, TextEdit::singleline(&mut r.text).font(regular(13.5)).desired_width(rect.width()));
    if !r.focused {
        r.focused = true;
        field.request_focus();
    }
    if !field.lost_focus() {
        return None;
    }
    let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
    let text = rename.take()?.text.trim().to_string();
    (!cancelled && !text.is_empty()).then_some(text)
}

/// Draws the highlight of a list row, and returns the colors to use on it.
fn row_background(ui: &Ui, s: &Studio, r: &egui::Response, rect: Rect, selected: bool) -> Palette {
    let c = s.palette;
    let on = motion::flag(ui.ctx(), r.id.with("on"), selected, 0.16);
    skin::row(ui.painter(), &c, rect, motion::hover(ui, r), on);
    skin::on_row(&c, on)
}

pub fn scenes(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    let mut add = false;
    let on_air = s.on_air.as_ref().map(|a| a.id);
    let header = |ui: &mut Ui, s: &mut Studio| {
        add = icon_button(ui, &c, icons::ADD, "Add scene", false).clicked();
        if on_air.is_some() {
            return;
        }
        let r = icon_button(ui, &c, icons::SWITCH, "How scenes change", false);
        widgets::pop(egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(130.0);
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(egui::RichText::new(t("Transition")).font(bold(13.0)));
                super::app::transition_picker(ui, s, 110.0);
            });
        }));
    };
    widgets::card_with(ui, &c, rect, "Scenes", s, header, |ui, s| {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for scene in s.project.scenes.clone() {
                let (row, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                r.widget_info(|| {
                    WidgetInfo::selected(Role::Button, true, scene.id == s.project.active, &scene.name)
                });
                let c = row_background(ui, s, &r, row, scene.id == s.project.active);
                if s.rename.as_ref().is_some_and(|n| n.id == scene.id) {
                    if let Some(name) = rename_field(ui, &mut s.rename, row.shrink2(vec2(6.0, 3.0))) {
                        s.edit(|p| p.scenes.iter_mut().filter(|x| x.id == scene.id).for_each(|x| x.name = name.clone()));
                    }
                    continue;
                }
                elided(ui.painter(), row.left_center() + vec2(14.0, 0.0), &scene.name, regular(14.0), c.text, row.width() - 36.0);
                if on_air == Some(scene.id) {
                    ui.painter().circle_filled(row.right_center() - vec2(14.0, 0.0), 4.5, c.danger);
                }
                if r.clicked() && scene.id != s.project.active {
                    s.project.active = scene.id;
                    s.selected = None;
                }
                if r.double_clicked() {
                    s.rename = Some(Rename { id: scene.id, text: scene.name.clone(), focused: false });
                }
                widgets::pop(r.context_menu(|ui| {
                    widgets::menu_space(ui, 140.0);
                    if widgets::menu_item(ui, Some(Glyph::Text), "Rename") {
                        s.rename = Some(Rename { id: scene.id, text: scene.name.clone(), focused: false });
                        ui.close();
                    }
                    if widgets::menu_item(ui, Some(Glyph::Window), "Duplicate") {
                        s.edit(|p| {
                            p.duplicate_scene(scene.id);
                        });
                        s.selected = None;
                        ui.close();
                    }
                    let more = s.project.scenes.len() > 1;
                    if ui.add_enabled_ui(more, |ui| widgets::menu_item(ui, Some(Glyph::Close), "Delete")).inner {
                        s.edit(|p| {
                            p.remove_scene(scene.id);
                        });
                        s.selected = None;
                        ui.close();
                    }
                }));
            }
        });
    });
    if add {
        s.edit(|p| {
            p.add_scene("Scene");
        });
        s.selected = None;
        s.rename = Some(Rename { id: s.project.active, text: s.project.scene().name.clone(), focused: false });
    }
}

pub fn sources(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    let mut new = None;
    let header = |ui: &mut Ui| {
        let r = icon_button(ui, &c, icons::ADD, "Add source", false);
        widgets::pop(egui::Popup::menu(&r).show(|ui| {
            ui.set_min_width(190.0);
            new = add_menu(ui, &c);
        }));
    };
    widgets::card(ui, &c, rect, "Sources", header, |ui| {
        if s.project.scene().items.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new(t("Nothing here yet.\nUse + to add a source.")).color(c.muted));
            });
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let count = s.project.scene().items.len();
            let top = ui.cursor().top();
            // The list shows the front item first, the reverse of drawing order.
            for index in (0..count).rev() {
                let item = s.project.scene().items[index].clone();
                let (row, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click_and_drag());
                r.widget_info(|| WidgetInfo::selected(Role::Button, true, s.selected == Some(item.id), &item.name));
                let c = row_background(ui, s, &r, row, s.selected == Some(item.id));
                if s.rename.as_ref().is_some_and(|n| n.id == item.id) {
                    if let Some(name) = rename_field(ui, &mut s.rename, row.shrink2(vec2(6.0, 5.0))) {
                        s.edit(|p| p.item_mut(item.id).into_iter().for_each(|i| i.name = name.clone()));
                    }
                    continue;
                }
                let status = s.items.get(&item.id).map(|i| i.1.clone());
                let waiting = match &status {
                    Some(Status::Waiting(why)) if item.visible => Some(why.clone()),
                    _ => None,
                };
                let dim = if item.visible { 1.0 } else { 0.45 };
                let tile = Rect::from_center_size(row.left_center() + vec2(20.0, 0.0), Vec2::splat(26.0));
                art::tile(ui.painter(), &c, tile, kind_icon(&item.kind), kind_hue(&item.kind), dim, 0.0);
                if waiting.is_some() {
                    let badge = tile.right_bottom() - vec2(2.0, 3.0);
                    ui.painter().circle(badge, 4.5, Color32::from_rgb(0xff, 0xb0, 0x20), Stroke::new(1.5, c.panel));
                }
                let (x, width) = (row.left() + 42.0, row.width() - 42.0 - 66.0);
                let y = row.center().y;
                if let Some(why) = &waiting {
                    elided(ui.painter(), pos2(x, y - 7.5), &item.name, regular(13.5), c.text, width);
                    elided(ui.painter(), pos2(x, y + 8.5), why, regular(11.5), c.muted, width);
                } else {
                    elided(ui.painter(), pos2(x, y), &item.name, regular(14.0), fade(c.text, dim), width);
                }
                let buttons = Rect::from_min_max(pos2(row.right() - 64.0, row.top() + 4.0), row.max - vec2(2.0, 4.0));
                ui.scope_builder(UiBuilder::new().id_salt(item.id).max_rect(buttons), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (glyph, tip) =
                            if item.visible { (icons::SHOW, "Hide") } else { (icons::HIDE, "Show") };
                        if icon_button(ui, &c, glyph, tip, false).clicked() {
                            s.edit(|p| p.item_mut(item.id).into_iter().for_each(|i| i.visible = !i.visible));
                        }
                        let (glyph, tip) = if item.locked {
                            (icons::LOCK, "Unlock")
                        } else {
                            (icons::UNLOCK, "Lock in place")
                        };
                        if icon_button(ui, &c, glyph, tip, item.locked).clicked() {
                            s.edit(|p| p.item_mut(item.id).into_iter().for_each(|i| i.locked = !i.locked));
                        }
                    });
                });
                if r.clicked() || r.drag_started() || r.secondary_clicked() {
                    s.selected = Some(item.id);
                }
                if r.double_clicked() {
                    s.editor = Some(Editor::edit(&item));
                }
                if r.drag_started() {
                    s.history.push(s.project.clone());
                }
                if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                    let shown = (((p.y - top) / 40.0).floor().max(0.0) as usize).min(count - 1);
                    let to = count - 1 - shown;
                    let items = &mut s.project.scene_mut().items;
                    if let Some(from) = items.iter().position(|i| i.id == item.id).filter(|f| *f != to) {
                        let moved = items.remove(from);
                        items.insert(to, moved);
                    }
                }
                widgets::pop(r.context_menu(|ui| item_menu(ui, s, item.id)));
            }
        });
    });
    if let Some(kind) = new {
        s.add_source(kind);
    }
}

fn add_menu(ui: &mut Ui, c: &super::theme::Palette) -> Option<SourceKind> {
    let text = |text: &str| SourceKind::Text {
        text: text.into(),
        font: "Segoe UI".into(),
        size: 72.0,
        color: [255; 4],
        bold: true,
    };
    let browser = SourceKind::Browser {
        url: String::new(),
        size: (800, 600),
        css: crate::model::DEFAULT_CSS.into(),
        muted: false,
        keep: true,
    };
    let options = [
        ("Game", "Any fullscreen game", SourceKind::Game),
        ("Window", "One app", SourceKind::Window { title: String::new(), exe: String::new() }),
        ("Screen", "A whole display", SourceKind::Screen { device: String::new(), cursor: true }),
        ("Webcam", "Camera or capture card", SourceKind::Webcam { name: String::new(), link: String::new() }),
        ("Browser", "Alerts, chat, any web page", browser),
        ("Image", "Logo, overlay, frame", SourceKind::Image { path: Default::default() }),
        ("Text", "Title or label", text("Your text")),
        ("Color", "Solid background", SourceKind::Color { color: [c.accent.r(), c.accent.g(), c.accent.b(), 255] }),
    ];
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (name, about, kind) in options {
        let (rect, r) = ui.allocate_exact_size(vec2(230.0, 44.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let h = motion::hover(ui, &r);
        let c = &skin::menu_row(ui.painter(), c, rect, h);
        let tile = Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), Vec2::splat(30.0));
        art::tile(ui.painter(), c, tile, kind_icon(&kind), kind_hue(&kind), 1.0, 0.0);
        let at = rect.left_center() + vec2(48.0, 0.0);
        ui.painter().text(at - vec2(0.0, 8.0), Align2::LEFT_CENTER, t(name), bold(13.5), c.text);
        ui.painter().text(at + vec2(0.0, 9.0), Align2::LEFT_CENTER, t(about), regular(11.5), c.muted);
        if r.clicked() {
            picked = Some(kind);
            ui.close();
        }
    }
    picked
}

/// Right-click menu for an item, shared by the source list and the preview.
pub fn item_menu(ui: &mut Ui, s: &mut Studio, id: u64) {
    let Some(item) = s.project.scene().items.iter().find(|i| i.id == id).cloned() else { return };
    widgets::menu_space(ui, 190.0);
    let hit = |ui: &mut Ui, text: &str| {
        let sign = match text {
            "Properties" => Some(Glyph::Settings),
            "Load the page again" => Some(Glyph::Refresh),
            "Rename" => Some(Glyph::Text),
            "Duplicate" => Some(Glyph::Window),
            "Fit to canvas" => Some(Glyph::Screen),
            "Flip horizontally" => Some(Glyph::Switch),
            "Take a screenshot of it" => Some(Glyph::Camera),
            "Remove" => Some(Glyph::Close),
            _ => None,
        };
        let clicked = widgets::menu_item(ui, sign, text);
        if clicked {
            ui.close();
        }
        clicked
    };
    if hit(ui, "Properties") {
        s.editor = Some(Editor::edit(&item));
    }
    if matches!(item.kind, SourceKind::Browser { .. }) && hit(ui, "Load the page again") {
        s.commands.push(Command::Reload(item.kind.clone()));
    }
    if hit(ui, "Rename") {
        s.rename = Some(super::panels::Rename { id, text: item.name.clone(), focused: false });
    }
    if hit(ui, "Duplicate") {
        s.duplicate_item(id);
    }
    ui.separator();
    if !matches!(item.kind, SourceKind::Text { .. }) && hit(ui, "Fit to canvas") {
        s.edit(|p| p.item_mut(id).into_iter().for_each(|i| i.layout = Layout::Fit));
    }
    if hit(ui, "Center") {
        let canvas = s.project.canvas;
        s.adjust(id, |t| (t.x, t.y) = ((canvas.0 as f32 - t.w) / 2.0, (canvas.1 as f32 - t.h) / 2.0));
    }
    if hit(ui, "Flip horizontally") {
        s.adjust(id, |t| t.flip_h = !t.flip_h);
    }
    if hit(ui, "Flip vertically") {
        s.adjust(id, |t| t.flip_v = !t.flip_v);
    }
    let t = item.transform;
    if t.crop_l + t.crop_t + t.crop_r + t.crop_b > 0.0
        && hit(ui, "Remove crop")
        && let Some(src) = s.source_size(id)
    {
        s.adjust(id, |t| {
            let (kx, ky) = (t.w / (src.0 - t.crop_l - t.crop_r), t.h / (src.1 - t.crop_t - t.crop_b));
            (t.x, t.y) = (t.x - t.crop_l * kx, t.y - t.crop_t * ky);
            (t.w, t.h) = (src.0 * kx, src.1 * ky);
            (t.crop_l, t.crop_t, t.crop_r, t.crop_b) = (0.0, 0.0, 0.0, 0.0);
        });
    }
    ui.separator();
    let mut opacity = t.opacity * 100.0;
    let r = ui.add(egui::Slider::new(&mut opacity, 5.0..=100.0).suffix("%").fixed_decimals(0).text("Opacity"));
    if r.drag_started() || (r.changed() && !r.dragged()) {
        s.history.push(s.project.clone());
    }
    if r.changed()
        && let Some(i) = s.project.item_mut(id)
    {
        i.transform.opacity = opacity / 100.0;
    }
    if hit(ui, "Take a screenshot of it") {
        s.commands.push(Command::Screenshot(Some(id)));
    }
    ui.separator();
    if hit(ui, "Remove") {
        s.remove_item(id);
    }
}

pub fn mixer(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    let mut open = false;
    let header = |ui: &mut Ui| open = icon_button(ui, &c, icons::SETTINGS, "Audio settings", false).clicked();
    widgets::card(ui, &c, rect, "Mixer", header, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let signals = s.signals();
        // The first two always have a place. The others appear once they are in use.
        let shown: Vec<usize> = (0..CHANNELS).filter(|i| *i < 2 || s.settings.audio.channels[*i].enabled).collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for i in shown {
                let k = &s.shared.channels[i];
                let connected = k.connected.load(std::sync::atomic::Ordering::Relaxed);
                strip(ui, &c, i, &mut s.settings.audio.channels[i], connected, k.gated(), signals);
            }
        });
    });
    if open {
        s.page = Page::Settings;
        s.section = super::settings::Section::Audio;
    }
}

fn strip(
    ui: &mut Ui,
    c: &super::theme::Palette,
    channel: usize,
    a: &mut AudioChannel,
    connected: bool,
    gated: bool,
    signals: crate::model::Signals,
) {
    let (name, mic) = CHANNEL_NAMES[channel];
    let glyphs = if mic { (icons::MIC, icons::MIC_OFF) } else { (icons::VOLUME, icons::MUTE) };
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 66.0), Sense::hover());
    let x = rect.left() + 42.0;
    let right = rect.right() - 6.0;
    let button = Rect::from_min_size(rect.min + vec2(4.0, 16.0), Vec2::splat(30.0));
    ui.scope_builder(UiBuilder::new().id_salt((name, "mute")).max_rect(button), |ui| {
        ui.add_enabled_ui(a.enabled, |ui| {
            let (glyph, tip) = if a.muted { (glyphs.1, "Unmute") } else { (glyphs.0, "Mute") };
            if icon_button(ui, c, glyph, tip, a.muted).clicked() {
                a.muted = !a.muted;
            }
        });
    });
    let p = ui.painter();
    p.text(pos2(x, rect.top() + 9.0), Align2::LEFT_CENTER, name, bold(13.0), c.text);
    let state = match (a.enabled, connected, a.muted) {
        (false, ..) => "Off".to_string(),
        (_, false, _) => "No device".to_string(),
        (.., true) => "Muted".to_string(),
        _ if gated && a.talk == Talk::PushToTalk => "Hold key to talk".to_string(),
        _ if gated => "Held quiet".to_string(),
        _ if a.gain_db <= -60.0 => "Silent".to_string(),
        _ => format!("{:+.1} dB", a.gain_db),
    };
    p.text(pos2(right, rect.top() + 9.0), Align2::RIGHT_CENTER, t(&state), regular(12.0), c.muted);
    let meter = Rect::from_min_max(pos2(x, rect.top() + 21.0), pos2(right, rect.top() + 33.0));
    let light = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let back = mix(c.well(), c.text, 0.1);
    let colors = [light(signals.quiet), light(signals.good), light(signals.loud), back];
    p.add(PaintCallback { rect: meter, callback: Arc::new(Live::Meter { channel, colors }) });
    let slider = Rect::from_min_max(pos2(x - 7.0, rect.top() + 38.0), pos2(right + 7.0, rect.top() + 58.0));
    ui.scope_builder(UiBuilder::new().id_salt((name, "gain")).max_rect(slider), |ui| {
        ui.add_enabled_ui(a.enabled, |ui| {
            // Quadratic travel gives the useful range around 0 dB most of the space.
            let mut pos = ((a.gain_db + 60.0) / 72.0).max(0.0).powi(2);
            let unity = (60.0f32 / 72.0).powi(2);
            let r = widgets::slider(ui, c, &mut pos, (0.0, 1.0), unity, slider.width());
            if r.changed() {
                let db = pos.sqrt() * 72.0 - 60.0;
                a.gain_db = if db.abs() < 0.6 { 0.0 } else { (db * 10.0).round() / 10.0 };
            }
            r.on_hover_text(&*t("Double-click for 0 dB"));
        });
    });
}

pub fn controls(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    skin::pane(ui.painter(), &c, rect, Pane::Box);
    let inner = rect.shrink(12.0);
    ui.scope_builder(UiBuilder::new().id_salt("controls").max_rect(inner), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let recording = s.stats.recording;
        let (big, r) = ui.allocate_exact_size(vec2(inner.width(), 52.0), Sense::click());
        let waiting = s.countdown.map(|at| at.saturating_duration_since(std::time::Instant::now()).as_secs_f32().ceil());
        r.widget_info(|| {
            let name = if recording { "Stop recording" } else if waiting.is_some() { "Cancel the countdown" } else { "Start recording" };
            WidgetInfo::labeled(Role::Button, true, name)
        });
        let (h, press) = (motion::hover(ui, &r), motion::press(ui, &r));
        let on = motion::flag(ui.ctx(), r.id.with("on"), recording, 0.3);
        let red = Color32::from_rgb(0xc8, 0x1e, 0x2c);
        let color = mix(c.accent, red, on);
        skin::strong(ui.painter(), &c, big, c.look.button.min(29.0), color, h, press, 1.0);
        let ink = super::theme::readable_on(color);
        // A record mark that turns into a stop square while recording.
        let mark = big.left_center() + vec2(29.0, 0.0);
        let ring = c.look.skin == Skin::Dash;
        let small = if ring { 0.62 } else { 1.0 };
        if ring {
            skin::ring(ui.painter(), mark, 20.0, on * std::f32::consts::TAU, 1.0 + 3.0 * on, mix(c.accent2, Color32::from_rgb(0xff, 0x50, 0x40), on));
        }
        if ring {
            ui.painter().circle_filled(mark, 7.5, fade(Color32::from_rgb(0xd8, 0x24, 0x30), 1.0 - on));
        } else {
            ui.painter().circle_stroke(mark, 10.0, Stroke::new(1.8, fade(ink, 1.0 - on)));
            ui.painter().circle_filled(mark, 5.4, fade(ink, 1.0 - on));
        }
        let square = Rect::from_center_size(mark, Vec2::splat(15.0 * small));
        let stop = if ring { color } else { ink };
        ui.painter().rect_filled(square, 3.0 * small, fade(stop, on));
        let at = big.left_center() + vec2(54.0, 0.0);
        if recording {
            let time = clock(s.stats.seconds);
            ui.painter().text(at - vec2(0.0, 9.0), Align2::LEFT_CENTER, time, bold(18.0), ink);
            let what = if s.stats.paused { "Paused, click to stop" } else { "Recording, click to stop" };
            ui.painter().text(at + vec2(0.0, 12.0), Align2::LEFT_CENTER, t(what), regular(12.0), ink);
        } else if let Some(left) = waiting {
            ui.painter().text(at - vec2(0.0, 9.0), Align2::LEFT_CENTER, t(&format!("Starting in {left:.0}")), bold(18.0), ink);
            ui.painter().text(at + vec2(0.0, 12.0), Align2::LEFT_CENTER, t("Click to cancel"), regular(12.0), ink);
        } else {
            ui.painter().text(at, Align2::LEFT_CENTER, t("Start recording"), bold(16.0), ink);
        }
        if r.has_focus() {
            ui.painter().rect_stroke(big.expand(3.0), 32.0, Stroke::new(1.5, c.accent), StrokeKind::Outside);
        }
        let key = |k: &str| if k.is_empty() { "No hotkey set".to_string() } else { k.to_string() };
        if r.on_hover_text(&*t(&key(s.settings.hotkeys.first(Action::Record)))).clicked() {
            if recording {
                s.stop_clicked();
            } else {
                s.start_recording();
            }
        }

        let half = (inner.width() - 8.0) / 2.0;
        ui.horizontal(|ui| {
            let (glyph, text) = if s.stats.paused { (icons::PLAY, "Resume") } else { (icons::PAUSE, "Pause") };
            let r = small_action(ui, &c, glyph, text, half, recording, None);
            if r.on_hover_text(&*t(&key(s.settings.hotkeys.first(Action::Pause)))).clicked() {
                s.commands.push(Command::TogglePause);
            }
            let on = s.settings.replay.enabled;
            let fill = on.then(|| (s.stats.replay_seconds / s.settings.replay.seconds as f64).min(1.0) as f32);
            let r = small_action(ui, &c, icons::REPLAY, "Save replay", half, true, fill);
            let tip = if on {
                format!("{:.0} seconds ready. {}", s.stats.replay_seconds, key(s.settings.hotkeys.first(Action::SaveReplay)))
            } else {
                "The replay buffer is off. Click to set it up.".into()
            };
            if r.on_hover_text(&*t(&tip)).clicked() {
                if on {
                    s.commands.push(Command::SaveReplay);
                } else {
                    s.page = Page::Settings;
                    s.section = super::settings::Section::Replay;
                }
            }
        });

        live_button(ui, s, inner.width());

        let st = &s.stats;
        let v = &s.settings.video;
        let codec = if v.codec == crate::model::Codec::Hevc { "HEVC" } else { "H.264" };
        let mut lines = vec![if recording {
            let lost = st.dropped + st.late;
            ("Dropped frames".to_string(), if lost == 0 { "None".to_string() } else { lost.to_string() })
        } else {
            ("Video".into(), format!("{} x {}, {} fps", v.width, v.height, v.fps.label()))
        }];
        lines.push(if recording {
            let parts = if st.parts > 1 { format!(" in {} files", st.parts) } else { String::new() };
            ("File size".into(), format!("{}{parts}", bytes(st.bytes)))
        } else {
            let rate = match v.rate() {
                Rate::Fixed | Rate::Target => format!("quality {}", v.level),
                Rate::Lossless => "lossless".into(),
                _ => format!("{:.0} Mbps", v.bitrate_kbps() as f32 / 1000.0),
            };
            ("Format".into(), format!("{codec}, {rate}"))
        });
        let replay = match s.settings.replay.enabled {
            true => format!("{:.0} of {} s, {}", st.replay_seconds.floor(), s.settings.replay.seconds, bytes(st.replay_bytes as u64)),
            false => "Off".into(),
        };
        lines.push(("Replay buffer".into(), replay));
        if let Some(free) = st.free_space {
            lines.push(("Free space".into(), bytes(free)));
        }
        if let Some(l) = &st.stream {
            let quality = if l.dropped > 0 {
                format!("{:.1} Mbps, {} lost", l.kbps as f32 / 1000.0, l.dropped)
            } else {
                format!("{:.1} Mbps, none lost", l.kbps as f32 / 1000.0)
            };
            lines.insert(0, ("Stream".into(), quality));
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        let fits = ((inner.bottom() - ui.cursor().top() + 4.0) / 20.0).floor().max(0.0) as usize;
        for (left, right) in lines.into_iter().take(fits) {
            let (line, _) = ui.allocate_exact_size(vec2(inner.width(), 16.0), Sense::hover());
            ui.painter().text(line.left_center(), Align2::LEFT_CENTER, t(&left), regular(12.5), c.muted);
            ui.painter().text(line.right_center(), Align2::RIGHT_CENTER, t(&right), regular(12.5), c.text);
        }
    });
}

/// Tells a stream from a recording, which is red.
pub const LIVE: Color32 = Color32::from_rgb(0x80, 0x35, 0xd6);

/// Goes live, and shows how that is going.
fn live_button(ui: &mut Ui, s: &mut Studio, width: f32) {
    use crate::stream::Status;
    let c = s.palette;
    let Some(l) = s.stats.stream.clone() else {
        let r = small_action(ui, &c, icons::LIVE, "Go live", width, true, None);
        let key = s.settings.hotkeys.first(Action::Stream);
        let tip = match (s.settings.stream.ready(), key) {
            (false, _) => "Click to choose your service and enter your stream key".to_string(),
            (_, "") => format!("Starts streaming to {}", s.settings.stream.service.info().name),
            (_, k) => k.to_string(),
        };
        if r.on_hover_text(&*t(&tip)).clicked() {
            s.live_clicked();
        }
        return;
    };
    let (rect, r) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let (text, hint, color) = match &l.status {
        _ if l.stopping => ("Ending the stream".to_string(), "end now", c.warn),
        Status::Connecting => ("Connecting".into(), "cancel", c.warn),
        Status::Waiting(n, at) => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            let left = at.saturating_duration_since(std::time::Instant::now()).as_secs_f32().ceil();
            (format!("Try {n} in {left:.0} s"), "give up", c.warn)
        }
        _ => (format!("LIVE  {}", clock(l.seconds)), "end", LIVE),
    };
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, if l.stopping { "End now" } else { "End the stream" }));
    let (h, press) = (motion::hover(ui, &r), motion::press(ui, &r));
    skin::strong(ui.painter(), &c, rect, c.look.button.min(17.0), color, h, press, 1.0);
    let ink = super::theme::readable_on(color);
    icon(ui.painter(), rect.left_center() + vec2(20.0, 0.0), icons::LIVE, 14.0, ink);
    ui.painter().text(rect.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, t(&text), bold(13.5), ink);
    let hint = format!("Click to {hint}");
    ui.painter().text(rect.right_center() - vec2(16.0, 0.0), Align2::RIGHT_CENTER, t(&hint), regular(12.0), ink);
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 19.0, Stroke::new(1.5, c.accent), StrokeKind::Outside);
    }
    let tip = match l.behind_ms {
        0..=300 => format!("Healthy. Aiming for {:.1} Mbps.", l.target_kbps as f32 / 1000.0),
        ms => format!("The connection is {ms} ms behind. Aiming for {:.1} Mbps.", l.target_kbps as f32 / 1000.0),
    };
    if r.on_hover_text(&*t(&tip)).clicked() {
        s.live_clicked();
    }
}

/// A button in the controls card. `fill` shows how full the replay buffer is.
fn small_action(
    ui: &mut Ui,
    c: &super::theme::Palette,
    glyph: Glyph,
    text: &str,
    width: f32,
    enabled: bool,
    fill: Option<f32>,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 34.0), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    let (h, press) = if enabled { (motion::hover(ui, &r), motion::press(ui, &r)) } else { (0.0, 0.0) };
    let alpha = if enabled { 1.0 } else { 0.55 };
    skin::button(ui.painter(), c, rect, c.look.button.min(20.0), h, press, alpha);
    if let Some(f) = fill.filter(|f| *f > 0.02) {
        let part = Rect::from_min_size(rect.min, vec2(rect.width() * f, rect.height()));
        skin::progress(&ui.painter_at(part), c, rect, c.look.button.min(20.0));
    }
    let ink = if enabled { c.text } else { fade(c.muted, 0.5) };
    // Narrow buttons get smaller words.
    let fit = |size: f32| ui.painter().layout_no_wrap(t(text).into_owned(), bold(size), ink);
    let label = Some(fit(13.0)).filter(|l| l.size().x + 34.0 <= width).unwrap_or_else(|| fit(11.5));
    let x = rect.center().x - (label.size().x + 22.0) / 2.0;
    icon(ui.painter(), pos2(x + 7.0, rect.center().y), glyph, 14.0, ink);
    ui.painter().galley(pos2(x + 22.0, rect.center().y - label.size().y / 2.0), label, ink);
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 22.0, Stroke::new(1.5, c.accent), StrokeKind::Outside);
    }
    r
}
