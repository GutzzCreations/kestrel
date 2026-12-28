//! Hotkey settings.

use crate::lang::t;
use super::{
    app::Studio,
    settings::choose,
    theme::Palette,
    widgets::{self, Kind, icon, icon_button, icons, note, row_also, section},
};
use crate::{
    hotkeys::{self, Action},
    model::{HotkeyFocus, Hotkeys},
};
use egui::{Role, Sense, TextEdit, Ui, WidgetInfo, vec2};

/// What the next key press is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Capture {
    /// Set a hotkey, in place of an old one if given.
    Set(Action, Option<String>),
    /// Find out what a key does.
    Find,
}

/// Takes the key the user presses while a hotkey is being set.
pub fn capture(ui: &mut Ui, s: &mut Studio) {
    let Some(wanted) = s.capturing.clone() else { return };
    let pressed = ui.input(|input| {
        input.events.iter().find_map(|e| match e {
            egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => Some(None),
            egui::Event::Key { key, pressed: true, modifiers, .. } => {
                hotkeys::from_egui(*key, *modifiers).map(Some)
            }
            egui::Event::PointerButton { button, pressed: true, modifiers, .. } => {
                hotkeys::from_button(*button, *modifiers).map(Some)
            }
            _ => None,
        })
    });
    match (pressed, wanted) {
        (None, _) => return,
        (Some(None), _) => {}
        (Some(Some(text)), Capture::Find) => s.key_filter = Some(text),
        (Some(Some(text)), Capture::Set(action, old)) => {
            if let Some(old) = old {
                s.settings.hotkeys.remove(&old);
            }
            s.settings.hotkeys.add(action, text);
        }
    }
    s.capturing = None;
}

/// One action with its combinations.
pub fn binding(ui: &mut Ui, s: &mut Studio, c: &Palette, action: Action, name: &str) {
    let keys = s.settings.hotkeys.get(action).to_vec();
    let refused = s.refused.lock().clone();
    let about = if keys.iter().any(|k| refused.contains(k)) {
        "Another app already uses this one"
    } else if keys.iter().any(|k| hotkeys::is_typing_key(k)) && !matches!(action, Action::Talk(_)) {
        "Also goes off when you type this key in other apps"
    } else {
        ""
    };
    row_also(ui, c, name, about, "hotkey", |ui| {
        let adding = Capture::Set(action, None);
        let waiting = s.capturing.as_ref() == Some(&adding);
        if keys != Hotkeys::default().get(action)
            && icon_button(ui, c, icons::UNDO, "Back to the default", false).clicked()
        {
            s.settings.hotkeys.reset(action);
        }
        if !keys.is_empty() && !waiting && icon_button(ui, c, icons::ADD, "Add another key", false).clicked() {
            s.capturing = Some(adding.clone());
        }
        if keys.is_empty() || waiting {
            let (text, kind) = if waiting { ("Press keys...", Kind::Primary) } else { ("Not set", Kind::Normal) };
            let r = widgets::button(ui, c, None, text, kind);
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Set key: {name}")));
            if r.clicked() {
                s.capturing = (!waiting).then_some(adding);
            }
        }
        for k in keys.iter().rev() {
            if icon_button(ui, c, icons::CLOSE, &format!("Remove {k}"), false).clicked() {
                s.settings.hotkeys.remove(k);
            }
            let change = Capture::Set(action, Some(k.clone()));
            let waiting = s.capturing.as_ref() == Some(&change);
            let (text, kind) = if waiting { ("Press keys...", Kind::Primary) } else { (k.as_str(), Kind::Normal) };
            if widgets::button(ui, c, None, text, kind).clicked() {
                s.capturing = (!waiting).then_some(change);
            }
            if refused.contains(k) {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                icon(ui.painter(), r.center(), icons::WARNING, 14.0, c.warn);
            }
        }
    });
}

pub fn show(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    if !widgets::searching() {
        section(ui, c, "Find a hotkey", |ui| {
            ui.horizontal(|ui| {
                let field = TextEdit::singleline(&mut s.key_search).hint_text(t("By name").into_owned()).desired_width(220.0);
                let r = ui.add(field.margin(vec2(10.0, 7.0)));
                r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Find a hotkey by name"));
                let waiting = s.capturing == Some(Capture::Find);
                let text = match (&s.key_filter, waiting) {
                    (_, true) => "Press a key...",
                    (Some(k), _) => k,
                    _ => "By key",
                };
                let kind = if waiting { Kind::Primary } else { Kind::Normal };
                if widgets::button(ui, c, Some(icons::KEYBOARD), text, kind).clicked() {
                    s.capturing = (!waiting).then_some(Capture::Find);
                }
                let filtered = s.key_filter.is_some() || !s.key_search.is_empty();
                if filtered && icon_button(ui, c, icons::CLOSE, "Show all hotkeys", false).clicked() {
                    s.key_filter = None;
                    s.key_search.clear();
                }
            });
        });
    }
    let words = s.key_search.to_lowercase();
    let all = hotkeys::actions(&s.project, &s.settings);
    let wanted: Vec<_> = all
        .into_iter()
        .filter(|(group, a, name)| {
            let text = format!("{group} {name}").to_lowercase();
            let by_key = s.key_filter.as_ref().is_none_or(|k| s.settings.hotkeys.get(*a).contains(k));
            widgets::searching() || by_key && words.split_whitespace().all(|w| text.contains(w))
        })
        .collect();
    for list in wanted.chunk_by(|a, b| a.0 == b.0) {
        section(ui, c, &list[0].0, |ui| {
            for (_, action, name) in list {
                binding(ui, s, c, *action, name);
            }
        });
    }
    if wanted.is_empty() {
        note(ui, c, "No hotkey matches.");
        ui.add_space(12.0);
    }
    section(ui, c, "When hotkeys work", |ui| {
        row_also(ui, c, "Listen for hotkeys", "", "focus behavior", |ui| {
            let options = [
                (HotkeyFocus::Always, "Always, also in games"),
                (HotkeyFocus::NotInKestrel, "Only outside Kestrel"),
                (HotkeyFocus::OnlyInKestrel, "Only inside Kestrel"),
            ];
            choose(ui, "Listen for hotkeys", 210.0, &mut s.settings.ui.hotkey_focus, &options);
        });
        note(ui, c, "Any key works, and so do the extra mouse buttons. Click a key to change it, and press Esc to cancel.");
    });
}
