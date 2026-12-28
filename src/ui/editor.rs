//! The dialog for adding a source or changing its properties.

use crate::lang::t;
use super::{
    app::Studio,
    art,
    motion,
    panels::{kind_hue, kind_icon},
    skin,
    widgets::{self, Kind, toggle},
};
use crate::{
    capture::{
        list::{self, ScreenInfo, WindowInfo},
        webcam::{self, WebcamInfo},
    },
    model::{Item, SourceKind},
};
use egui::{Align2, ComboBox, Role, ScrollArea, Sense, TextEdit, Ui, WidgetInfo, vec2};
use parking_lot::Mutex;
use std::{path::PathBuf, sync::Arc};

const FONTS: &[&str] = &[
    "Segoe UI", "Bahnschrift", "Impact", "Arial", "Georgia", "Trebuchet MS", "Verdana", "Consolas", "Comic Sans MS",
];

pub struct Editor {
    /// The item being changed, or `None` when adding.
    target: Option<u64>,
    name: String,
    kind: SourceKind,
    windows: Vec<WindowInfo>,
    screens: Vec<ScreenInfo>,
    webcams: Vec<WebcamInfo>,
    /// Filled in by the file dialog's thread.
    picked: Arc<Mutex<Option<PathBuf>>>,
}

impl Editor {
    pub fn add(kind: SourceKind) -> Self {
        Self::new(None, kind.type_name().to_string(), kind)
    }

    pub fn edit(item: &Item) -> Self {
        Self::new(Some(item.id), item.name.clone(), item.kind.clone())
    }

    fn new(target: Option<u64>, name: String, kind: SourceKind) -> Self {
        let mut e = Self {
            target,
            name,
            kind,
            windows: Vec::new(),
            screens: Vec::new(),
            webcams: Vec::new(),
            picked: Default::default(),
        };
        e.refresh();
        e
    }

    fn refresh(&mut self) {
        match &mut self.kind {
            SourceKind::Window { .. } => self.windows = list::windows(),
            SourceKind::Screen { .. } => self.screens = list::screens(),
            SourceKind::Webcam { name, link } => {
                self.webcams = webcam::list();
                if link.is_empty()
                    && let Some(w) = self.webcams.first()
                {
                    (*name, *link) = (w.name.clone(), w.link.clone());
                }
            }
            _ => {}
        }
    }

    fn ready(&self) -> bool {
        match &self.kind {
            SourceKind::Window { exe, .. } => !exe.is_empty(),
            SourceKind::Webcam { link, .. } => !link.is_empty(),
            SourceKind::Browser { url, .. } => !url.trim().is_empty(),
            SourceKind::Image { path } => !path.as_os_str().is_empty(),
            SourceKind::Text { text, .. } => !text.trim().is_empty(),
            _ => true,
        }
    }
}

pub fn show(ui: &mut Ui, s: &mut Studio) {
    let Some(mut e) = s.editor.take() else { return };
    if let Some(path) = e.picked.lock().take() {
        if let SourceKind::Browser { url, .. } = &mut e.kind {
            *url = path.display().to_string();
        } else {
            e.kind = SourceKind::Image { path: path.clone() };
        }
        if e.target.is_none()
            && let Some(stem) = path.file_stem()
        {
            e.name = stem.to_string_lossy().into_owned();
        }
    }
    let c = s.palette;
    let (mut save, mut cancel) = (false, false);
    let modal = widgets::modal(ui.ctx(), "source editor", |ui| {
        ui.set_width(460.0);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            art::tile(ui.painter(), &c, r, kind_icon(&e.kind), kind_hue(&e.kind), 1.0, 0.0);
            let verb = if e.target.is_some() { "Edit" } else { "Add" };
            skin::question(ui, &c, &format!("{} {}", t(verb), t(e.kind.type_name()).to_lowercase()));
        });
        ui.add_space(8.0);
        fields(ui, s, &mut e);
        ui.add_space(10.0);
        ui.label(egui::RichText::new(t("Name")).size(12.5).color(c.muted));
        ui.add(TextEdit::singleline(&mut e.name).desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
        ui.add_space(14.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = if e.target.is_some() { "Save" } else { "Add" };
            ui.add_enabled_ui(e.ready(), |ui| save = widgets::answer(ui, &c, text, Kind::Primary).clicked());
            cancel = widgets::answer(ui, &c, "Cancel", Kind::Normal).clicked();
        });
    });
    if save {
        s.finish_editor(e.target, e.name.trim(), e.kind);
    } else if !cancel && !modal.should_close() {
        s.editor = Some(e);
    }
}

fn fields(ui: &mut Ui, s: &Studio, e: &mut Editor) {
    let c = s.palette;
    let adding = e.target.is_none();
    let label = |ui: &mut Ui, t: &str| {
        ui.label(egui::RichText::new(crate::lang::t(t)).size(12.5).color(c.muted));
    };
    let mut refresh = false;
    match &mut e.kind {
        SourceKind::Game => {
            ui.label(&*t("Shows whichever game or app is running fullscreen, and switches by itself."));
            ui.label(
                egui::RichText::new(t("If a game stays black, set it to borderless or windowed fullscreen.")).color(c.muted),
            );
        }
        SourceKind::Window { title, exe } => {
            ui.horizontal(|ui| {
                label(ui, "Pick an open window");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    refresh = widgets::icon_button(ui, &c, widgets::icons::REFRESH, "Refresh list", false).clicked();
                });
            });
            ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if e.windows.is_empty() {
                    ui.label(&*t("No open windows found"));
                }
                for w in &e.windows {
                    let on = w.exe == *exe && w.title == *title;
                    let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                    let on = motion::flag(ui.ctx(), hit.id.with("on"), on, 0.16);
                    skin::row(ui.painter(), &c, r, motion::hover(ui, &hit), on);
                    let c = skin::on_row(&c, on);
                    let at = r.left_center() + vec2(12.0, 0.0);
                    let width = r.width() - 24.0;
                    widgets::elided(ui.painter(), at - vec2(0.0, 8.0), &w.title, widgets::regular(13.5), c.text, width);
                    widgets::elided(ui.painter(), at + vec2(0.0, 9.0), &w.exe, widgets::regular(11.5), c.muted, width);
                    if hit.clicked() {
                        (*title, *exe) = (w.title.clone(), w.exe.clone());
                        if adding {
                            e.name = w.title.chars().take(40).collect();
                        }
                    }
                }
            });
        }
        SourceKind::Screen { device, cursor } => {
            label(ui, "Display");
            let name = |i: usize, d: &ScreenInfo| {
                let primary = if d.primary { ", main" } else { "" };
                format!("Display {} ({} x {}{primary})", i + 1, d.width, d.height)
            };
            let current = e.screens.iter().position(|d| d.device == *device).unwrap_or(0);
            let text = e.screens.get(current).map(|d| name(current, d)).unwrap_or("No display".into());
            widgets::combo(ComboBox::from_id_salt("display").width(ui.available_width()).selected_text(text), ui, |ui| {
                for (i, d) in e.screens.iter().enumerate() {
                    if ui.selectable_label(i == current, name(i, d)).clicked() {
                        *device = d.device.clone();
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                toggle(ui, &c, cursor, "Show mouse pointer");
                ui.label(&*t("Show mouse pointer"));
            });
        }
        SourceKind::Webcam { name, link } => {
            label(ui, "Camera");
            let text = if name.is_empty() { "No camera found" } else { name.as_str() }.to_string();
            widgets::combo(ComboBox::from_id_salt("camera").width(ui.available_width()).selected_text(text), ui, |ui| {
                for w in &e.webcams {
                    if ui.selectable_label(w.link == *link, &w.name).clicked() {
                        (*name, *link) = (w.name.clone(), w.link.clone());
                    }
                }
            });
        }
        SourceKind::Browser { url, size, css, muted, keep } => {
            label(ui, "Address, for example the link from your alert or chat service");
            ui.horizontal(|ui| {
                let field = TextEdit::singleline(url).hint_text(t("https://").into_owned()).desired_width(318.0).margin(vec2(10.0, 7.0));
                let r = ui.add(field);
                r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Address"));
                if widgets::button(ui, &c, Some(widgets::icons::FOLDER), "File", Kind::Normal).clicked() {
                    let (out, wake) = (e.picked.clone(), s.waker.clone());
                    std::thread::spawn(move || {
                        if let Some(p) = rfd::FileDialog::new().add_filter(t("Web pages"), &["html", "htm"]).pick_file() {
                            *out.lock() = Some(p);
                            wake();
                        }
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(&*t("Page size"));
                ui.add(egui::DragValue::new(&mut size.0).range(16..=4096).speed(2.0));
                ui.label("x");
                ui.add(egui::DragValue::new(&mut size.1).range(16..=4096).speed(2.0).suffix(" px"));
                let canvas = s.project.canvas;
                if *size != canvas && widgets::button(ui, &c, None, "Like the canvas", Kind::Normal).clicked() {
                    *size = canvas;
                }
            });
            ui.add_space(4.0);
            for (on, name, hint) in [
                (muted, "Mute the page", "Otherwise its sound plays on this PC, and is recorded as desktop audio"),
                (keep, "Keep it loaded in other scenes", "Off, it loads again each time and uses nothing in between"),
            ] {
                ui.horizontal(|ui| {
                    toggle(ui, &c, on, name).on_hover_text(&*t(&hint));
                    ui.label(&*t(name)).on_hover_text(&*t(&hint));
                });
            }
            ui.add_space(4.0);
            label(ui, "Extra style (CSS)");
            let field = TextEdit::multiline(css).desired_rows(3).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0));
            ui.add(field.font(egui::TextStyle::Monospace));
        }
        SourceKind::Image { path } => {
            label(ui, "Image file");
            ui.horizontal(|ui| {
                if widgets::button(ui, &c, Some(widgets::icons::FOLDER), "Browse", Kind::Normal).clicked() {
                    let (out, wake) = (e.picked.clone(), s.waker.clone());
                    std::thread::spawn(move || {
                        let types = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"];
                        if let Some(p) = rfd::FileDialog::new().add_filter(t("Images"), &types).pick_file() {
                            *out.lock() = Some(p);
                            wake();
                        }
                    });
                }
                let shown = path.file_name().map(|n| n.to_string_lossy().into_owned());
                ui.add(egui::Label::new(shown.unwrap_or("Nothing chosen".into())).truncate());
            });
        }
        SourceKind::Text { text, font, size, color, bold } => {
            ui.add(
                TextEdit::multiline(text).desired_rows(3).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                widgets::combo(ComboBox::from_id_salt("font").width(150.0).selected_text(font.as_str()), ui, |ui| {
                    for f in FONTS {
                        ui.selectable_value(font, f.to_string(), *f);
                    }
                });
                ui.add(egui::DragValue::new(size).range(8.0..=800.0).speed(1.0).suffix(" px").fixed_decimals(0));
                ui.color_edit_button_srgba_unmultiplied(color);
                toggle(ui, &c, bold, "Bold");
                ui.label(&*t("Bold"));
            });
        }
        SourceKind::Color { color } => {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba_unmultiplied(color);
                let hex = format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
                let (r, _) = ui.allocate_exact_size(vec2(90.0, 24.0), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, hex, widgets::regular(13.5), c.text);
            });
        }
    }
    if refresh {
        e.refresh();
    }
}
