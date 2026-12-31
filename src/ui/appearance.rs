//! What the user can change about the look: used by the Themes page and by the settings.

use super::{
    app::Studio,
    art::{self, Hue, Icon},
    motion,
    settings::choose,
    theme::{ACCENTS, Palette, THEMES, mix},
    widgets::{self, Kind, bold, row, row_also, section, segmented, toggle},
};
use crate::{lang::t, model::*};
use egui::{Align2, Color32, DragValue, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};

/// Colors, icons, shapes and text.
pub fn look(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    section(ui, c, "Accent color", |ui| {
        row(ui, c, "Accent", "Replaces the main color in every theme", |ui| accents(ui, s, c));
    });
    let u = &mut s.settings.ui;
    section(ui, c, "Icons", |ui| {
        row_also(ui, c, "Icon style", "Each theme has its own. A choice here applies to all of them.", "icons glyphs symbols", |_| {});
        if !widgets::searching() {
            icon_styles(ui, c, &mut u.icons);
        }
    });
    section(ui, c, "Shape and surface", |ui| {
        row_also(ui, c, "Corners", "", "rounded square radius", |ui| {
            let options = [(Corners::Theme, "From the theme"), (Corners::Square, "Square"), (Corners::Soft, "Soft"), (Corners::Round, "Round")];
            segmented(ui, c, &mut u.corners, &options);
        });
        row_also(ui, c, "Backdrop", "The picture behind the panels", "background wallpaper scenery", |ui| {
            segmented(ui, c, &mut u.backdrop, &[(Backdrop::Full, "Full"), (Backdrop::Subtle, "Subtle"), (Backdrop::Off, "Off")]);
        });
        row_also(ui, c, "Solid panels", "Nothing shines through from behind", "transparency glass opacity", |ui| {
            toggle(ui, c, &mut u.solid_panels, "Solid panels");
        });
    });
    section(ui, c, "Text and size", |ui| {
        row_also(ui, c, "Typeface", "", "font text letters", |ui| choose(ui, "Typeface", 170.0, &mut u.typeface, &Typeface::ALL));
        row_also(ui, c, "Interface size", "Ctrl with + and - changes it too. Never larger than fits the window.", "zoom scale bigger smaller", |ui| {
            segmented(ui, c, &mut u.scale, &[(80, "80%"), (90, "90%"), (100, "100%"), (110, "110%"), (125, "125%"), (150, "150%")]);
        });
    });
    section(ui, c, "Day and night", |ui| {
        row_also(ui, c, "Follow Windows", "One theme while Windows is light, another while it is dark", "dark mode light mode automatic", |ui| {
            toggle(ui, c, &mut u.follow_windows, "Follow Windows");
        });
        ui.add_enabled_ui(u.follow_windows, |ui| {
            for (title, id, dark, value) in [("By day", "Theme by day", false, &mut u.day_theme), ("By night", "Theme by night", true, &mut u.theme)] {
                let mut i = THEMES.iter().position(|t| t.name == value.as_str()).unwrap_or(0);
                let was = i;
                // The one in use stays on the list, even if it is a light one by night.
                let options: Vec<_> = THEMES.iter().enumerate().filter(|(n, t)| t.is_dark() == dark || *n == i).map(|(n, t)| (n, t.name)).collect();
                row(ui, c, title, "", |ui| choose(ui, id, 170.0, &mut i, &options));
                if i != was {
                    *value = THEMES[i].name.into();
                }
            }
        });
    });
}

/// Which parts of the window show, and where.
pub fn layout(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let u = &mut s.settings.ui;
    section(ui, c, "Layout", |ui| {
        row_also(ui, c, "Navigation", "", "sidebar rail left right", |ui| {
            segmented(ui, c, &mut u.nav_right, &[(false, "Left"), (true, "Right")]);
        });
        row_also(ui, c, "Names under the icons", "In the navigation", "labels sidebar compact", |ui| {
            toggle(ui, c, &mut u.nav_labels, "Names under the icons");
        });
        row_also(ui, c, "Panels", "Below the preview. The record button always stays.", "hide show dock scenes sources mixer", |ui| {
            for (on, name) in [(&mut u.show_mixer, "Mixer"), (&mut u.show_sources, "Sources"), (&mut u.show_scenes, "Scenes")] {
                if widgets::chip(ui, c, name, *on).clicked() {
                    *on = !*on;
                }
            }
        });
        row_also(ui, c, "Panel height", "Lower leaves more room for the preview", "dock size", |ui| {
            segmented(ui, c, &mut u.dock, &[(DockSize::Small, "Low"), (DockSize::Normal, "Normal"), (DockSize::Tall, "Tall")]);
        });
    });
    section(ui, c, "Notices", |ui| {
        row_also(ui, c, "Where they appear", "", "notifications toast corner position", |ui| {
            let options = [
                (Corner::TopRight, "Top right"),
                (Corner::TopLeft, "Top left"),
                (Corner::BottomRight, "Bottom right"),
                (Corner::BottomLeft, "Bottom left"),
            ];
            choose(ui, "Where they appear", 150.0, &mut u.notices, &options);
        });
        row_also(ui, c, "Stay for", "Problems stay a little longer", "notifications duration seconds", |ui| {
            ui.add(DragValue::new(&mut u.notice_seconds).range(2..=30).suffix(" s"));
        });
        row_also(ui, c, "Only problems", "No notice when something was saved", "quiet silent notifications", |ui| {
            toggle(ui, c, &mut u.quiet, "Only problems");
        });
        row_also(ui, c, "Sounds", "When a recording starts or stops and when a replay is saved. Desktop sound records them too.", "beep tone audio chime", |ui| {
            toggle(ui, c, &mut u.sounds, "Sounds");
        });
    });
}

/// Starting up and the window itself.
pub fn window(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let u = &mut s.settings.ui;
    section(ui, c, "Starting up", |ui| {
        row_also(ui, c, "Start with Windows", "Opens Kestrel when you sign in", "autostart boot login", |ui| {
            toggle(ui, c, &mut u.start_with_windows, "Start with Windows");
        });
        row_also(ui, c, "Start minimized", "Waits in the taskbar. Hotkeys and the replay buffer work.", "tray background hidden", |ui| {
            toggle(ui, c, &mut u.start_minimized, "Start minimized");
        });
        row_also(ui, c, "Remember the window", "Its size and place", "position", |ui| {
            toggle(ui, c, &mut u.remember_window, "Remember the window");
        });
        row_also(ui, c, "Always on top", "Stays in front of other windows", "pin foreground", |ui| {
            toggle(ui, c, &mut u.on_top, "Always on top");
        });
    });
}

fn accents(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    ui.spacing_mut().item_spacing.x = 6.0;
    let accent = &mut s.settings.ui.accent;
    ui.add_enabled_ui(accent.is_some(), |ui| {
        if widgets::button(ui, c, None, "Use the theme's own accent", Kind::Normal).clicked() {
            *accent = None;
        }
    });
    let mut custom = accent.unwrap_or([c.accent.r(), c.accent.g(), c.accent.b()]);
    if ui.color_edit_button_srgb(&mut custom).on_hover_text(&*t("Pick any color")).changed() {
        *accent = Some(custom);
    }
    for a in ACCENTS.iter().rev() {
        let (r, hit) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::click());
        let name = format!("Accent #{:02X}{:02X}{:02X}", a[0], a[1], a[2]);
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let h = motion::hover(ui, &hit);
        ui.painter().circle_filled(r.center(), 8.5 + h, Color32::from_rgb(a[0], a[1], a[2]));
        if *accent == Some(*a) {
            ui.painter().circle_stroke(r.center(), 11.5, Stroke::new(1.8, c.text));
        }
        if hit.clicked() {
            *accent = Some(*a);
        }
    }
}

/// Every finish as a small picture of itself.
fn icon_styles(ui: &mut Ui, c: &Palette, chosen: &mut Option<IconSet>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let own = [(None, "From the theme")];
        for (set, name) in own.into_iter().chain(IconSet::ALL.iter().map(|(s, n)| (Some(*s), *n))) {
            let (r, hit) = ui.allocate_exact_size(vec2(112.0, 78.0), Sense::click());
            let on = *chosen == set;
            hit.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
            let h = motion::hover(ui, &hit);
            let p = ui.painter();
            let radius = c.look.button.min(10.0);
            p.rect_filled(r, radius, mix(c.panel, c.raised, 0.7 + 0.3 * h));
            let (width, edge) = if on { (2.0, c.accent) } else { (1.0, mix(c.border, c.accent, 0.5 * h)) };
            p.rect_stroke(r, radius, Stroke::new(width, edge), StrokeKind::Inside);
            for (i, (icon, hue)) in [(Icon::Studio, Hue::Blue), (Icon::Sound, Hue::Green), (Icon::Replay, Hue::Purple)].into_iter().enumerate() {
                let at = Rect::from_center_size(pos2(r.center().x + (i as f32 - 1.0) * 33.0, r.top() + 29.0), Vec2::splat(27.0));
                art::tile_as(p, c, set.unwrap_or(c.look.icons), at, icon, hue, 1.0, 0.0);
            }
            let ink = if on { c.text } else { mix(c.muted, c.text, h) };
            p.text(pos2(r.center().x, r.bottom() - 14.0), Align2::CENTER_CENTER, t(name), bold(12.0), ink);
            if hit.clicked() {
                *chosen = set;
            }
        }
    });
    ui.add_space(6.0);
}
