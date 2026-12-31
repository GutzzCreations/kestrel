//! The themes page. Each card is a small working picture of the app in that theme.

use crate::lang::t;
use super::{
    aero,
    art::{self, Hue, Icon},
    app::Studio,
    motion,
    skin::{self, Pane},
    theme::{self, ACCENTS, Palette, Skin, THEMES, mix},
    widgets::{self, Kind, bold, gradient, icon, icons, regular, row, section},
};
use egui::{Align2, Color32, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, Role, pos2, vec2};

pub fn show(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    ui.scope_builder(UiBuilder::new().id_salt("themes").max_rect(rect), |ui| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let gap = 14.0;
            let width = ui.available_width() - 14.0;
            let columns = ((width + gap) / (220.0 + gap)).floor().max(1.0);
            let card = vec2((width - gap * (columns - 1.0)) / columns, 176.0);
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for line in THEMES.chunks(columns as usize) {
                ui.horizontal(|ui| {
                    for t in line {
                        let on = s.settings.ui.theme == t.name;
                        // Cards show the custom accent too, so what you see is what you get.
                        let p = theme::find(t.name, s.settings.ui.accent);
                        if theme_card(ui, &c, &p, t.name, t.blurb, card, on) {
                            s.settings.ui.theme = t.name.into();
                        }
                    }
                });
            }
            ui.add_space(12.0);
            section(ui, &c, "Accent color", |ui| {
                row(ui, &c, "Accent", "Replaces the main color in every theme", |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let accent = &mut s.settings.ui.accent;
                    let mut custom = accent.unwrap_or([c.accent.r(), c.accent.g(), c.accent.b()]);
                    if ui.color_edit_button_srgb(&mut custom).on_hover_text(&*t("Pick any color")).changed() {
                        *accent = Some(custom);
                    }
                    for a in ACCENTS.iter().rev() {
                        let (r, hit) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        let name = format!("Accent #{:02X}{:02X}{:02X}", a[0], a[1], a[2]);
                        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                        let fill = Color32::from_rgb(a[0], a[1], a[2]);
                        let h = motion::hover(ui, &hit);
                        ui.painter().circle_filled(r.center(), 10.0 + h, fill);
                        if *accent == Some(*a) {
                            ui.painter().circle_stroke(r.center(), 14.0, Stroke::new(2.0, c.text));
                        }
                        if hit.clicked() {
                            *accent = Some(*a);
                        }
                    }
                });
                ui.add_enabled_ui(s.settings.ui.accent.is_some(), |ui| {
                    if widgets::button(ui, &c, None, "Use the theme's own accent", Kind::Normal).clicked() {
                        s.settings.ui.accent = None;
                    }
                });
            });
        });
    });
}

fn theme_card(ui: &mut Ui, c: &Palette, p: &Palette, name: &str, blurb: &str, size: egui::Vec2, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    let h = motion::hover(ui, &r);
    let rect = rect.translate(vec2(0.0, -3.0 * h));
    let paint = ui.painter().clone();
    let edge = if on { c.accent } else { mix(c.border, c.accent, h * 0.7) };
    let mut frame = *c;
    frame.border = edge;
    skin::pane(&paint, &frame, rect, Pane::Box);
    if on {
        paint.rect_stroke(rect, c.look.corner, Stroke::new(2.5, c.accent), StrokeKind::Inside);
    }

    // A miniature of the main screen.
    let mini = Rect::from_min_max(rect.min + vec2(8.0, 8.0), pos2(rect.right() - 8.0, rect.bottom() - 48.0));
    aero::backdrop(&paint.with_clip_rect(paint.clip_rect().intersect(mini)), mini, p);
    let tiles = p.look.skin == Skin::Dash;
    let rail = Rect::from_min_size(mini.min + vec2(5.0, 5.0), vec2(if tiles { 30.0 } else { 23.0 }, mini.height() - 10.0));
    let pane = |r: Rect| skin::mini(&paint, p, r);
    if !tiles {
        pane(rail);
    }
    for (i, (icon, hue)) in [(Icon::Studio, Hue::Blue), (Icon::Themes, Hue::Pink), (Icon::Settings, Hue::Steel)].into_iter().enumerate() {
        let step = if tiles { 34.0 } else { 21.0 };
        let tile = Rect::from_center_size(pos2(rail.center().x, rail.top() + 14.0 + i as f32 * step), vec2(17.0, 17.0));
        if tiles {
            pane(Rect::from_center_size(tile.center(), vec2(30.0, 28.0)));
        }
        art::tile(&paint, p, tile, icon, hue, 1.0, 0.0);
    }
    let left = rail.right() + 5.0;
    let split = mini.top() + mini.height() * 0.6;
    let free = Rect::from_min_max(pos2(left, mini.top() + 6.0), pos2(mini.right() - 7.0, split - 5.0));
    let stage = Rect::from_center_size(free.center(), vec2(free.height() * 16.0 / 9.0, free.height()));
    pane(stage);
    gradient(&paint, stage.shrink(3.0), mix(p.bg0, p.accent, 0.4), mix(p.bg1, p.accent2, 0.3));
    let dock = Rect::from_min_max(pos2(left, split), mini.max - vec2(7.0, 7.0));
    let w = (dock.width() - 8.0) / 3.0;
    for i in 0..3 {
        let cell = Rect::from_min_size(dock.min + vec2(i as f32 * (w + 4.0), 0.0), vec2(w, dock.height()));
        pane(cell);
        let line = |y: f32, f: f32, color| {
            let at = cell.min + vec2(5.0, y);
            paint.rect_filled(Rect::from_min_size(at, vec2((w - 10.0) * f, 3.0)), 1.5, color);
        };
        match i {
            0 => {
                line(7.0, 0.7, p.text);
                line(15.0, 0.9, p.muted);
                line(23.0, 0.55, p.muted);
            }
            1 => {
                line(9.0, 0.8, p.good);
                line(19.0, 0.5, p.accent2);
            }
            _ => {
                let b = Rect::from_center_size(cell.center(), vec2(w - 10.0, 14.0));
                skin::strong(&paint, p, b, p.look.button.min(7.0), p.accent, 0.0, 0.0, 1.0);
            }
        }
    }

    let at = pos2(rect.left() + 14.0, rect.bottom() - 32.0);
    paint.text(at, Align2::LEFT_CENTER, name, bold(14.0), c.text);
    paint.text(at + vec2(0.0, 17.0), Align2::LEFT_CENTER, t(blurb), regular(12.0), c.muted);
    if on {
        let dot = pos2(rect.right() - 22.0, rect.bottom() - 25.0);
        paint.circle_filled(dot, 10.0, c.accent);
        icon(&paint, dot, icons::CHECK, 10.0, c.on_accent);
    }
    r.clicked()
}
