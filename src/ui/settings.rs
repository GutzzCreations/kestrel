//! The settings page: navigation, search, and every section except sound and hotkeys.

use crate::lang::t;
use crate::engine::Event;
use super::{
    app::Studio, appearance,
    art::{self, Hue, Icon},
    glyphs::Glyph,
    motion, settings_audio, settings_keys, settings_stream, skin,
    theme::{Palette, mix},
    widgets::{self, Kind, bold, icon, icon_button, icons, note, row, row_also, section, segmented, toggle},
};
use crate::{
    encode::nvenc,
    model::*,
    output::naming,
};
use egui::{
    Align2, ComboBox, DragValue, Rect, Role, ScrollArea, Sense, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, vec2,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Video,
    Audio,
    Output,
    Replay,
    Stream,
    Hotkeys,
    Interface,
    General,
    Access,
}

pub const SECTIONS: [(Section, &str, Icon, Hue); 9] = [
    (Section::Video, "Video", Icon::Screen, Hue::Blue),
    (Section::Audio, "Audio", Icon::Sound, Hue::Green),
    (Section::Output, "Files", Icon::Files, Hue::Orange),
    (Section::Replay, "Replay buffer", Icon::Replay, Hue::Purple),
    (Section::Stream, "Streaming", Icon::Live, Hue::Red),
    (Section::Hotkeys, "Hotkeys", Icon::Keys, Hue::Teal),
    (Section::Interface, "Interface", Icon::Window, Hue::Blue),
    (Section::General, "General", Icon::Settings, Hue::Steel),
    (Section::Access, "Accessibility", Icon::Access, Hue::Pink),
];

pub fn show(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    let nav = Rect::from_min_size(rect.min, vec2(210.0, 104.0 + SECTIONS.len() as f32 * 41.0));
    widgets::panel(ui.painter(), &c, nav);
    ui.scope_builder(UiBuilder::new().id_salt("settings nav").max_rect(nav.shrink2(vec2(10.0, 8.0))), |ui| {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let (r, _) = ui.allocate_exact_size(vec2(120.0, 21.0), Sense::hover());
            skin::heading(ui.painter(), &c, r.left_center(), &t("Settings"), 15.0);
        });
        ui.add_space(12.0);
        search_field(ui, s, &c);
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        for (id, name, glyph, hue) in SECTIONS {
            let (r, hit) = ui.allocate_exact_size(vec2(190.0, 38.0), Sense::click());
            let here = s.section == id && s.search.is_empty();
            hit.widget_info(|| WidgetInfo::selected(Role::Button, true, here, name));
            let on = motion::flag(ui.ctx(), hit.id.with("on"), here, 0.2);
            let h = motion::hover(ui, &hit);
            skin::row(ui.painter(), &c, r, h, on);
            let tile = Rect::from_center_size(r.left_center() + vec2(24.0, 0.0), Vec2::splat(27.0));
            let c = skin::on_row(&c, on);
            art::tile(ui.painter(), &c, tile, glyph, hue, 1.0, on);
            let ink = mix(c.muted, c.text, on.max(h));
            ui.painter().text(r.left_center() + vec2(48.0, 0.0), Align2::LEFT_CENTER, t(name), bold(13.5), ink);
            if hit.clicked() {
                s.section = id;
                s.capturing = None;
                s.search.clear();
            }
        }
    });
    let query = s.search.trim().to_string();
    let key = if query.is_empty() { s.section as u64 } else { 99 };
    let arrived = motion::enter(ui.ctx(), egui::Id::unique("settings section"), key, 0.24);
    let body = Rect::from_min_max(egui::pos2(nav.right() + 12.0, rect.top()), rect.max);
    let body = body.translate(vec2(0.0, (18.0 * (1.0 - arrived)).round()));
    ui.scope_builder(UiBuilder::new().id_salt("settings body").max_rect(body), |ui| {
        let salt = if query.is_empty() { s.section as u8 } else { u8::MAX };
        ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(780.0);
            settings_keys::capture(ui, s);
            let locked = s.stats.recording || s.stats.stream.is_some();
            let live = s.stats.stream.is_some();
            let affected = matches!(s.section, Section::Video | Section::Audio) || live && s.section == Section::Stream;
            if locked && (!query.is_empty() || affected) {
                let until = if live { "your stream ends" } else { "you stop recording" };
                notice(ui, &c, icons::LOCK, &format!("Some of these are locked until {until}."));
            }
            if query.is_empty() {
                return page(ui, s, &c, s.section, !locked);
            }
            let found = widgets::search(&query, || {
                for (id, ..) in SECTIONS {
                    page(ui, s, &c, id, !locked);
                }
            });
            if found == 0 {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(t("Nothing matches")).font(bold(16.0)));
                    ui.label(egui::RichText::new(t("Try a shorter word, such as \"bitrate\" or \"mic\"")).color(c.muted));
                });
            }
        });
    });
}

fn search_field(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let field = TextEdit::singleline(&mut s.search).hint_text(t("Search settings").into_owned()).desired_width(190.0);
    // A fixed place, so nothing below moves while typing.
    let (place, _) = ui.allocate_exact_size(vec2(190.0, 33.0), Sense::hover());
    let r = ui.put(place, field.margin(egui::Margin { left: 30, right: 26, top: 7, bottom: 7 }));
    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Search settings"));
    icon(ui.painter(), r.rect.left_center() + vec2(15.0, 0.0), icons::SEARCH, 13.0, c.muted);
    if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
        r.request_focus();
    }
    if !s.search.is_empty() {
        let x = Rect::from_center_size(r.rect.right_center() - vec2(15.0, 0.0), Vec2::splat(30.0));
        let mut over = ui.new_child(UiBuilder::new().id_salt("clear search").max_rect(x));
        if icon_button(&mut over, c, icons::CLOSE, "Clear search", false).clicked() {
            s.search.clear();
        }
    }
}

fn page(ui: &mut Ui, s: &mut Studio, c: &Palette, section: Section, free: bool) {
    match section {
        Section::Video => video(ui, s, c, free),
        Section::Audio => settings_audio::show(ui, s, c, free),
        Section::Output => output(ui, s, c),
        Section::Replay => replay(ui, s, c),
        Section::Stream => settings_stream::show(ui, s, c),
        Section::Hotkeys => settings_keys::show(ui, s, c),
        Section::Interface => {
            appearance::look(ui, s, c);
            appearance::layout(ui, s, c);
        }
        Section::General => general(ui, s, c),
        Section::Access => access(ui, s, c),
    }
}

fn notice(ui: &mut Ui, c: &Palette, glyph: Glyph, text: &str) {
    egui::Frame::new().fill(mix(c.panel, c.warn, 0.12)).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            icon(ui.painter(), r.center(), glyph, 14.0, c.warn);
            ui.label(&*t(text));
        });
    });
    ui.add_space(12.0);
}

/// A drop-down list of named choices.
pub fn choose<T: PartialEq + Copy>(ui: &mut Ui, id: &str, width: f32, value: &mut T, options: &[(T, &str)]) {
    let current = options.iter().find(|o| o.0 == *value).map_or("", |o| o.1);
    let r = widgets::combo(ComboBox::from_id_salt(id).width(width).selected_text(&*t(current)), ui, |ui| {
        for (v, name) in options {
            ui.selectable_value(value, *v, &*t(name));
        }
    });
    r.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, id));
}

pub fn mbps(ui: &mut Ui, kbps: &mut u32, most: f32) {
    let mut v = *kbps as f32 / 1000.0;
    let drag = DragValue::new(&mut v).range(1.0..=most).speed(0.5).suffix(" Mbps");
    if ui.add(drag.custom_formatter(|n, _| ((n * 10.0).round() / 10.0).to_string())).changed() {
        *kbps = (v * 1000.0).round() as u32;
    }
}

fn video(ui: &mut Ui, s: &mut Studio, c: &Palette, free: bool) {
    let v = &mut s.settings.video;
    section(ui, c, "Picture", |ui| {
        ui.add_enabled_ui(free, |ui| {
            row_also(ui, c, "Resolution", "Size of the recorded video", "output scaled size 1080p 1440p 4k", |ui| {
                let mut size = (v.width, v.height);
                let options: Vec<_> = RESOLUTIONS.iter().map(|r| ((r.0, r.1), r.2)).collect();
                if segmented(ui, c, &mut size, &options) {
                    (v.width, v.height) = size;
                    if v.canvas == size {
                        v.canvas = (0, 0);
                    }
                }
            });
            row_also(ui, c, "Frame rate", "Up to 120 frames per second", "fps", |ui| {
                widgets::combo(ComboBox::from_id_salt("fps").width(130.0).selected_text(format!("{} fps", v.fps.label())), ui,
                    |ui| {
                        for f in FRAME_RATES.iter().rev() {
                            ui.selectable_value(&mut v.fps, *f, format!("{} fps", f.label()));
                        }
                    },
                );
            });
            row_also(ui, c, "Canvas", "Where you arrange sources. Make it bigger to record a shrunken copy.", "base resolution rescale", |ui| {
                let same = (v.width, v.height);
                let name = match v.canvas {
                    (0, 0) => "Same as the video".to_string(),
                    (w, h) => format!("{w} x {h}"),
                };
                widgets::combo(ComboBox::from_id_salt("canvas").width(170.0).selected_text(&*t(&name)), ui, |ui| {
                    ui.selectable_value(&mut v.canvas, (0, 0), &*t("Same as the video"));
                    for (w, h, _) in RESOLUTIONS.iter().rev().filter(|r| (r.0, r.1) != same) {
                        ui.selectable_value(&mut v.canvas, (*w, *h), format!("{w} x {h}"));
                    }
                });
            });
            if v.canvas != (0, 0) {
                row_also(ui, c, "Resize method", "How the canvas is scaled to the video", "downscale filter", |ui| {
                    let options = [
                        (Filter::Lanczos, "Sharpest (Lanczos)"),
                        (Filter::Bicubic, "Sharp (Bicubic)"),
                        (Filter::Area, "Smooth (Area)"),
                        (Filter::Bilinear, "Lightest (Bilinear)"),
                    ];
                    choose(ui, "Resize method", 190.0, &mut v.filter, &options);
                });
            }
        });
    });
    section(ui, c, "HDR", |ui| {
        ui.add_enabled_ui(free, |ui| {
            let words = "high dynamic range color space rec 2100 2020 10 bit p010 main10";
            row_also(ui, c, "Record in HDR", "For HDR screens and games. Uses HEVC. A stream stays normal.", words, |ui| {
                let mut now = if v.color_space.hdr() { v.color_space } else { ColorSpace::Rec709 };
                let options = [(ColorSpace::Rec709, "Off"), (ColorSpace::Pq, "HDR10 (PQ)"), (ColorSpace::Hlg, "HLG")];
                if segmented(ui, c, &mut now, &options) {
                    v.color_space = now;
                }
            });
            if v.color_space.hdr() {
                row_also(ui, c, "Ordinary white", "How bright windows, images and text appear", "sdr white level nits", |ui| {
                    ui.add(DragValue::new(&mut v.hdr_white).range(80..=480).speed(1.0).suffix(" nits"));
                });
                row_also(ui, c, "Brightest highlights", "Match your screen, or keep 1000", "hdr nominal peak level nits", |ui| {
                    ui.add(DragValue::new(&mut v.hdr_peak).range(400..=10_000).speed(5.0).suffix(" nits"));
                });
            }
        });
    });
    section(ui, c, "Quality", |ui| {
        ui.add_enabled_ui(free, |ui| {
            row_also(ui, c, "Format", "H.264 plays anywhere. HEVC makes smaller files.", "encoder codec h265", |ui| {
                let only_hevc = v.rate() == Rate::Lossless || v.color_space.hdr();
                ui.add_enabled_ui(!only_hevc, |ui| {
                    segmented(ui, c, &mut v.codec, &[(Codec::H264, "H.264"), (Codec::Hevc, "HEVC")]);
                });
            });
            let words = "bitrate cbr vbr cqp cq lossless rate control";
            row_also(ui, c, "Quality", "Custom opens every bitrate mode, lossless included", words, |ui| {
                let options = [
                    (Quality::Compact, "Compact"),
                    (Quality::Balanced, "Balanced"),
                    (Quality::High, "High"),
                    (Quality::Custom, "Custom"),
                ];
                segmented(ui, c, &mut v.quality, &options);
            });
            if v.quality == Quality::Custom {
                custom_quality(ui, c, v);
            }
            // Only HEVC files play back lossless or in HDR in ordinary players.
            if v.rate() == Rate::Lossless || v.color_space.hdr() {
                v.codec = Codec::Hevc;
            }
        });
        let gb = |kbps: u32| kbps as f64 * 3600.0 / 8.0 / 1e6;
        let text = match v.expected_kbps() {
            Some(k) => format!("About {:.0} Mbps, or {:.0} GB per hour.", k as f64 / 1000.0, gb(k)),
            None if v.rate() == Rate::Target => {
                format!("Size depends on the picture, up to {:.0} GB per hour.", gb(v.peak_kbps()))
            }
            None if v.rate() == Rate::Lossless => "Every pixel is kept. Files get huge, often over 100 GB per hour.".into(),
            None => "Size depends on what is on screen. Busy games take much more than a desktop.".into(),
        };
        note(ui, c, &text);
    });
    encoder(ui, s, c, free);
}

fn custom_quality(ui: &mut Ui, c: &Palette, v: &mut VideoSettings) {
    let about = match v.rate {
        Rate::Fixed => "Every frame looks equally good, whatever size it takes",
        Rate::Target => "Aims for a quality, but never goes over a limit",
        Rate::Variable => "An average size, with extra for busy moments",
        Rate::Constant => "Always the same size per second. Made for streaming.",
        Rate::Lossless => "A perfect copy. Uses HEVC and needs an NVIDIA card.",
    };
    row_also(ui, c, "Bitrate mode", about, "rate control cbr vbr cqp cq", |ui| {
        let mut options = vec![
            (Rate::Fixed, "Fixed quality (CQP)"),
            (Rate::Target, "Quality with a limit (CQ)"),
            (Rate::Variable, "Flexible bitrate (VBR)"),
            (Rate::Constant, "Steady bitrate (CBR)"),
            (Rate::Lossless, "Lossless"),
        ];
        options.truncate(if nvenc::available() { 5 } else { 4 });
        choose(ui, "Bitrate mode", 220.0, &mut v.rate, &options);
    });
    if matches!(v.rate, Rate::Constant | Rate::Variable) {
        row(ui, c, "Bitrate", "Higher looks better and takes more space", |ui| mbps(ui, &mut v.custom_kbps, 300.0));
    }
    if matches!(v.rate, Rate::Fixed | Rate::Target) {
        let about = match v.level {
            0..=14 => "Visually perfect, with very large files",
            15..=19 => "Excellent",
            20..=24 => "Good for most games",
            25..=30 => "Small files, visible loss",
            _ => "Very small files, poor picture",
        };
        row_also(ui, c, "Quality level", about, "cqp cq value", |ui| {
            ui.add(DragValue::new(&mut v.level).range(1..=51).speed(0.1));
            // Better to the right, although the number goes down.
            let mut good = 52.0 - v.level as f32;
            if widgets::slider(ui, c, &mut good, (12.0, 42.0), 32.0, 180.0).changed() {
                v.level = (52.0 - good).round() as u32;
            }
        });
    }
    if matches!(v.rate, Rate::Variable | Rate::Target) {
        row(ui, c, "Highest bitrate", "The limit for busy moments", |ui| mbps(ui, &mut v.max_kbps, 600.0));
    }
}

fn encoder(ui: &mut Ui, s: &mut Studio, c: &Palette, free: bool) {
    let open = s.fine_tuning || widgets::searching();
    let v = &mut s.settings.video;
    section(ui, c, "Fine-tuning", |ui| {
        row(ui, c, "Show encoder details", "The defaults suit nearly everyone", |ui| {
            toggle(ui, c, &mut s.fine_tuning, "Show encoder details");
            if ui.is_enabled() && free && widgets::button(ui, c, None, "Use defaults", Kind::Normal).clicked() {
                let d = VideoSettings::default();
                *v = VideoSettings {
                    color_space: d.color_space,
                    full_range: d.full_range,
                    keyframe_seconds: d.keyframe_seconds,
                    preset: d.preset,
                    tuning: d.tuning,
                    multipass: d.multipass,
                    profile: d.profile,
                    look_ahead: d.look_ahead,
                    adaptive: d.adaptive,
                    b_frames: d.b_frames,
                    extra: d.extra,
                    ..v.clone()
                };
            }
        });
        if !open {
            return;
        }
        let direct = nvenc::available();
        if !direct {
            note(ui, c, "Some of these need an NVIDIA card. Yours picks its own values for them.");
        }
        let quality_first = v.tuning == Tuning::Quality;
        ui.add_enabled_ui(free, |ui| {
            ui.add_enabled_ui(direct, |ui| {
                row_also(ui, c, "Effort", "More effort looks better at the same size, but keeps the encoder busier", "preset p1 p4 p6 p7", |ui| {
                    let options = [
                        (1, "P1, fastest"),
                        (2, "P2"),
                        (3, "P3"),
                        (4, "P4, balanced"),
                        (5, "P5"),
                        (6, "P6"),
                        (7, "P7, best looking"),
                    ];
                    choose(ui, "Effort", 170.0, &mut v.preset, &options);
                });
                row_also(ui, c, "Made for", "Low latency gives up quality to finish frames sooner", "tuning high quality ultra low latency", |ui| {
                    let options = [
                        (Tuning::Quality, "High quality"),
                        (Tuning::LowLatency, "Low latency"),
                        (Tuning::UltraLowLatency, "Lowest latency"),
                    ];
                    choose(ui, "Made for", 170.0, &mut v.tuning, &options);
                });
                row_also(ui, c, "Second look", "Checks each frame twice to spend bits better", "multipass two passes quarter full resolution", |ui| {
                    let options = [
                        (Multipass::Off, "Off (single pass)"),
                        (Multipass::Quarter, "Quick (quarter size)"),
                        (Multipass::Full, "Thorough (full size)"),
                    ];
                    let rate = v.rate();
                    ui.add_enabled_ui(!matches!(rate, Rate::Fixed | Rate::Lossless), |ui| {
                        choose(ui, "Second look", 190.0, &mut v.multipass, &options);
                    });
                });
                row_also(ui, c, "Look-ahead", "Plans 16 frames ahead. Uses more video memory, and replays end a moment earlier.", "lookahead", |ui| {
                    ui.add_enabled_ui(quality_first && v.rate() != Rate::Lossless, |ui| {
                        toggle(ui, c, &mut v.look_ahead, "Look-ahead");
                    });
                });
                row_also(ui, c, "Adaptive quality", "Gives detail to where the eye notices it", "adaptive quantization aq psycho visual", |ui| {
                    toggle(ui, c, &mut v.adaptive, "Adaptive quality");
                });
                row_also(ui, c, "B-frames", "Frames that borrow from both sides. Smaller files at the same quality.", "bframes", |ui| {
                    let none = v.b_frames > 0 && v.b_frames() == 0;
                    ui.add_enabled_ui(!none, |ui| {
                        segmented(ui, c, &mut v.b_frames, &[(0, "0"), (1, "1"), (2, "2"), (3, "3"), (4, "4")]);
                    });
                });
            });
            row_also(ui, c, "Profile", "High is best. The others are for very old players.", "main baseline", |ui| {
                ui.add_enabled_ui(v.codec == Codec::H264, |ui| {
                    let options = [(Profile::High, "High"), (Profile::Main, "Main"), (Profile::Baseline, "Baseline")];
                    segmented(ui, c, &mut v.profile, &options);
                });
            });
            row_also(ui, c, "Keyframe every", "Shorter makes seeking and trimming more exact, and files larger", "interval gop", |ui| {
                ui.add(DragValue::new(&mut v.keyframe_seconds).range(0..=20).speed(0.05).custom_formatter(|n, _| {
                    if n < 0.5 { "Automatic".into() } else { format!("{n:.0} s") }
                }));
            });
            if direct {
                extra_options(ui, c, "More encoder options", &mut v.extra);
            }
            row_also(ui, c, "Color space", "709 is right for HD and up", "601 bt709", |ui| {
                ui.add_enabled_ui(!v.color_space.hdr(), |ui| {
                    segmented(ui, c, &mut v.color_space, &[(ColorSpace::Rec709, "Rec. 709"), (ColorSpace::Rec601, "Rec. 601")]);
                });
            });
            row_also(ui, c, "Color range", "Full looks washed out or too dark in players that ignore it", "limited full", |ui| {
                segmented(ui, c, &mut v.full_range, &[(false, "Limited"), (true, "Full")]);
            });
        });
    });
}

/// A field for encoder settings that have no control of their own.
pub fn extra_options(ui: &mut Ui, c: &Palette, name: &str, text: &mut String) {
    row_also(ui, c, name, "For experts, such as aq-strength=8 max-qp=32", "custom encoder options text advanced", |ui| {
        let r = ui.add(TextEdit::singleline(text).desired_width(230.0).margin(vec2(10.0, 7.0)));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
        r.on_hover_ui(|ui| {
            for (name, low, high, about) in crate::model::ENCODER_OPTIONS {
                ui.label(format!("{name}  {low} - {high}: {}", t(about)));
            }
        });
    });
    if let Err(why) = crate::model::encoder_options(text) {
        note(ui, c, &format!("{why}. Nothing in this field applies until that is fixed."));
    }
}

/// Converts recordings of other programs, one after the other, in the background.
fn converter(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    section(ui, c, "Convert", |ui| {
        let about = "For recordings from OBS. Quick, loses no quality, and keeps the original.";
        row_also(ui, c, "MKV to MP4", about, "remux recordings", |ui| {
            if widgets::button(ui, c, Some(icons::SWITCH), "Choose files", Kind::Normal).clicked() {
                let shared = s.shared.clone();
                std::thread::spawn(move || {
                    let files = rfd::FileDialog::new().add_filter(t("MKV recordings"), &["mkv"]).pick_files();
                    for f in files.unwrap_or_default() {
                        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        shared.emit(match crate::mux::mkv::convert(&f) {
                            Ok(to) => Event::Converted(to),
                            Err(e) => Event::Error(format!("{name} was not converted. {e}")),
                        });
                    }
                });
            }
        });
    });
}

fn output(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    if let Some(f) = s.picked_folder.lock().take() {
        s.settings.output.folder = Some(f);
    }
    let folder = s.settings.output.folder.clone().unwrap_or_else(naming::default_folder);
    section(ui, c, "Where files go", |ui| {
        row_also(ui, c, "Save to", "", "recording path folder", |ui| {
            if widgets::button(ui, c, Some(icons::FOLDER), "Change", Kind::Normal).clicked() {
                let (out, wake, start) = (s.picked_folder.clone(), s.waker.clone(), folder.clone());
                std::thread::spawn(move || {
                    if let Some(p) = rfd::FileDialog::new().set_directory(start).pick_folder() {
                        *out.lock() = Some(p);
                        wake();
                    }
                });
            }
            if widgets::button(ui, c, None, "Open", Kind::Normal).clicked() {
                super::app::open_folder(&folder);
            }
        });
        note(ui, c, &folder.display().to_string());
        let o = &mut s.settings.output;
        row(ui, c, "A folder for each game", "", |ui| {
            toggle(ui, c, &mut o.folder_per_game, "A folder for each game");
        });
        row(ui, c, "Low space warning", "Recording always stops safely before the drive is full", |ui| {
            ui.add(DragValue::new(&mut o.low_disk_gb).range(1..=500).suffix(" GB"));
        });
    });
    section(ui, c, "File names", |ui| {
        let video = &s.settings.video;
        let names = naming::Names {
            app: Some("Hades"),
            scene: &s.project.scene().name,
            video,
            kind: naming::Kind::Recording,
        };
        let example = format!("Looks like: {}.mp4", naming::file_stem(&s.settings.output, &names));
        let o = &mut s.settings.output;
        row_also(ui, c, "Name", &example, "filename formatting pattern", |ui| {
            let r = ui.add(TextEdit::singleline(&mut o.pattern).desired_width(280.0).margin(vec2(10.0, 7.0)));
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Name pattern"));
            if o.pattern != DEFAULT_PATTERN && icon_button(ui, c, icons::UNDO, "Use the default name", false).clicked() {
                o.pattern = DEFAULT_PATTERN.into();
            }
        });
        if !widgets::searching() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.label(egui::RichText::new(t("Add:")).size(12.5).color(c.muted));
                for (token, about) in naming::TOKENS {
                    let word = token.trim_matches(['{', '}']);
                    if widgets::chip(ui, c, word, o.pattern.contains(token)).on_hover_text(&*t(about)).clicked() {
                        if o.pattern.contains(token) {
                            o.pattern = o.pattern.replace(token, "").split_whitespace().collect::<Vec<_>>().join(" ");
                        } else {
                            o.pattern = format!("{} {token}", o.pattern.trim());
                        }
                    }
                }
            });
            ui.add_space(12.0);
        }
        row(ui, c, "No spaces", "Uses underscores instead", |ui| {
            toggle(ui, c, &mut o.no_spaces, "No spaces");
        });
        row(ui, c, "Replace existing files", "Off, a number is added when the name is taken", |ui| {
            toggle(ui, c, &mut o.overwrite, "Replace existing files");
        });
        if o.overwrite {
            note(ui, c, "A new recording with the same name erases the old one.");
        }
    });
    section(ui, c, "Long recordings", |ui| {
        let o = &mut s.settings.output;
        let about = "Nothing is lost in between. A hotkey can also start a new file.";
        row_also(ui, c, "Split into several files", about, "automatic file splitting", |ui| {
            segmented(ui, c, &mut o.split, &[(Split::Off, "Never"), (Split::Time, "By length"), (Split::Size, "By size")]);
        });
        match o.split {
            Split::Off => {}
            Split::Time => row(ui, c, "New file every", "", |ui| {
                ui.add(DragValue::new(&mut o.split_minutes).range(1..=1440).suffix(" min"));
            }),
            Split::Size => row(ui, c, "New file after", "", |ui| {
                ui.add(DragValue::new(&mut o.split_mb).range(50..=1_000_000).speed(16.0).suffix(" MB"));
            }),
        }
    });
    converter(ui, s, c);
}

fn replay(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let v = &s.settings.video;
    let sound: u32 = s.settings.audio.plan().iter().map(|t| t.kbps).sum();
    let kbps = v.expected_kbps().map(|k| k + sound);
    let r = &mut s.settings.replay;
    section(ui, c, "Replay buffer", |ui| {
        row(ui, c, "Use the replay buffer", "Keeps what just happened in memory, ready to save with a hotkey", |ui| {
            toggle(ui, c, &mut r.enabled, "Use the replay buffer");
        });
        ui.add_enabled_ui(r.enabled, |ui| {
            row_also(ui, c, "Length", "", "maximum replay time seconds", |ui| {
                let options = [(15, "15s"), (30, "30s"), (60, "1 min"), (120, "2 min"), (300, "5 min")];
                ui.add(DragValue::new(&mut r.seconds).range(5..=1200).suffix(" s"));
                segmented(ui, c, &mut r.seconds, &options);
            });
            row_also(ui, c, "When it is full", "Start over empties it. Keep the latest drops only the oldest part.", "reset empty rolling loop", |ui| {
                segmented(ui, c, &mut r.when_full, &[(WhenFull::StartOver, "Start over"), (WhenFull::KeepLatest, "Keep the latest")]);
            });
            row_also(ui, c, "Start over after saving", "The next clip never repeats the one before", "reset empty clear", |ui| {
                toggle(ui, c, &mut r.clear_after_save, "Start over after saving");
            });
            row_also(ui, c, "Memory limit", "Reaching it early counts as full", "maximum ram", |ui| {
                ui.add(DragValue::new(&mut r.max_mb).range(64..=8192).speed(8.0).suffix(" MB"));
            });
            row_also(ui, c, "Name starts with", "Added in front of the usual file name", "prefix", |ui| {
                ui.add(TextEdit::singleline(&mut r.prefix).desired_width(160.0).margin(vec2(10.0, 7.0)));
            });
            row_also(ui, c, "Name ends with", "", "suffix", |ui| {
                ui.add(TextEdit::singleline(&mut r.suffix).desired_width(160.0).margin(vec2(10.0, 7.0)));
            });
        });
        let Some(kbps) = kbps else {
            return note(ui, c, "With this quality, the memory needed depends on what is on screen.");
        };
        let need = kbps as f64 * r.seconds as f64 / 8.0 / 1000.0;
        let text = if need > r.max_mb as f64 {
            let fits = r.max_mb as f64 * 8.0 * 1000.0 / kbps as f64;
            format!("At this quality {} MB holds about {fits:.0} seconds. Raise the limit to keep all {}.", r.max_mb, r.seconds)
        } else {
            format!("Uses about {need:.0} MB of memory at the current quality.")
        };
        note(ui, c, &text);
    });
}

fn general(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let mut look = false;
    section(ui, c, "Language", |ui| {
        row_also(ui, c, "Language", "", "language idioma sprache langue", |ui| {
            let mut options = vec![(Language::System, "Same as Windows")];
            options.extend(crate::lang::ALL);
            choose(ui, "Language", 180.0, &mut s.settings.ui.language, &options);
        });
    });
    appearance::window(ui, s, c);
    let u = &mut s.settings.ui;
    section(ui, c, "Preview", |ui| {
        row(ui, c, "Show the preview", "Off, the picture is not drawn. Recordings are not affected.", |ui| {
            toggle(ui, c, &mut u.preview, "Show the preview");
        });
        ui.add_enabled_ui(u.preview, |ui| {
            row(ui, c, "Preview smoothness", "Lower uses less of your graphics card", |ui| {
                segmented(ui, c, &mut u.preview_fps, &[(15, "15"), (30, "30"), (60, "60 fps")]);
            });
            row(ui, c, "Rest while gaming", "Stops drawing the preview when a game covers it", |ui| {
                toggle(ui, c, &mut u.pause_preview_in_game, "Rest while gaming");
            });
        });
        row_also(ui, c, "Show statistics", "Processor, memory and lost frames, over the preview", "stats dialog startup", |ui| {
            toggle(ui, c, &mut u.show_stats, "Show statistics");
        });
    });
    let t = &mut s.settings.transition;
    section(ui, c, "Changing scenes", |ui| {        row_also(ui, c, "Transition", "What viewers see when you switch", "fade cut slide stinger", |ui| {
            choose(ui, "Transition", 150.0, &mut t.kind, &TransitionKind::ALL);
        });
        ui.add_enabled_ui(t.kind != TransitionKind::Cut, |ui| {
            row_also(ui, c, "Transition length", "", "duration", |ui| {
                ui.add(DragValue::new(&mut t.ms).range(50..=5000).speed(5.0).suffix(" ms"));
            });
        });
        ui.add_enabled_ui(t.kind.has_direction(), |ui| {
            row(ui, c, "Moves", "For slide, cover and wipe", |ui| {
                let all = [(Direction::Left, "Left"), (Direction::Right, "Right"), (Direction::Up, "Up"), (Direction::Down, "Down")];
                segmented(ui, c, &mut t.direction, &all);
            });
        });
        row_also(ui, c, "Studio mode", "Two pictures: one to prepare a scene, one with what viewers see", "preview program", |ui| {
            toggle(ui, c, &mut u.studio_mode, "Studio mode");
        });
        row_also(ui, c, "Swap after going on the air", "In studio mode, the scene that was on becomes the preview", "swap preview program scenes", |ui| {
            toggle(ui, c, &mut t.swap, "Swap after going on the air");
        });
    });
    section(ui, c, "Moving sources", |ui| {
        row_also(ui, c, "Snap into place", "Hold Ctrl while dragging to do the opposite", "source alignment snapping", |ui| {
            toggle(ui, c, &mut u.snapping, "Snap into place");
        });
        row(ui, c, "Snap to", "", |ui| {
            for (on, name) in
                [(&mut u.snap_sources, "Other sources"), (&mut u.snap_center, "Center"), (&mut u.snap_edges, "Edges")]
            {
                if widgets::chip(ui, c, name, *on).clicked() {
                    *on = !*on;
                }
            }
        });
        row_also(ui, c, "Snap distance", "How close it has to come", "sensitivity", |ui| {
            ui.add(DragValue::new(&mut u.snap_distance).range(1..=60).suffix(" px"));
        });
    });
    section(ui, c, "Ask and warn", |ui| {
        row_also(ui, c, "Count down before recording", "Time to get ready. 0 starts right away.", "timer delay countdown", |ui| {
            ui.add(DragValue::new(&mut u.countdown).range(0..=30).suffix(" s"));
        });
        row(ui, c, "Ask before stopping", "When you click the stop button. Hotkeys stop right away.", |ui| {
            toggle(ui, c, &mut u.confirm_stop, "Ask before stopping");
        });
        row(ui, c, "Ask before quitting", "While something is being recorded. It is saved either way.", |ui| {
            toggle(ui, c, &mut u.confirm_quit, "Ask before quitting");
        });
        row(ui, c, "Silent mic alert", "Warns once if your mic picks up nothing for 30 seconds", |ui| {
            toggle(ui, c, &mut u.silent_mic_alert, "Silent mic alert");
        });
    });
    section(ui, c, "Kestrel itself", |ui| {
        row(ui, c, "Hide Kestrel from recordings", "Screen captures, also in other apps, show nothing where this window is", |ui| {
            toggle(ui, c, &mut u.hide_from_capture, "Hide Kestrel from recordings");
        });
        row_also(ui, c, "Importance to Windows", "Raise it if recordings stutter while the processor is full", "process priority", |ui| {
            let options = [
                (Priority::High, "High"),
                (Priority::AboveNormal, "Above normal"),
                (Priority::Normal, "Normal"),
                (Priority::BelowNormal, "Below normal"),
                (Priority::Idle, "Idle"),
            ];
            choose(ui, "Importance to Windows", 160.0, &mut u.priority, &options);
        });
    });
    section(ui, c, "Updates", |ui| {
        let version = format!("This is version {}", crate::update::VERSION);
        if crate::update::SOURCE.is_none() {
            return row_also(ui, c, "Kestrel", &version, "update channel version", |_| {});
        }
        row_also(ui, c, "Tell me about", &version, "update channel version beta stable", |ui| {
            let options = [(Updates::Stable, "New versions"), (Updates::Beta, "Previews too"), (Updates::Off, "Nothing")];
            segmented(ui, c, &mut u.updates, &options);
        });
        row(ui, c, "Look now", "Opens nothing and installs nothing by itself", |ui| {
            look = widgets::button(ui, c, None, "Look for updates", Kind::Normal).clicked();
        });
    });
    if look {
        super::app::look_for_updates(s, true);
    }
}

fn access(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let signals = s.signals();
    let u = &mut s.settings.ui;
    section(ui, c, "Colors that tell you something", |ui| {
        let about = "For the sound meters and the outlines around sources";
        row_also(ui, c, "Colors", about, "color blind preset different", |ui| {
            let options = [
                (ColorPreset::Theme, "From the theme"),
                (ColorPreset::BlueOrange, "Blue and orange (red-green)"),
                (ColorPreset::TealRed, "Teal and red (blue-yellow)"),
                (ColorPreset::HighContrast, "High contrast"),
                (ColorPreset::Custom, "My own"),
            ];
            let before = u.colors;
            choose(ui, "Colors", 230.0, &mut u.colors, &options);
            if u.colors == ColorPreset::Custom && before != ColorPreset::Custom {
                // Start from what was on screen.
                u.custom_colors = signals;
            }
        });
        let custom = u.colors == ColorPreset::Custom;
        let mut shown = if custom { u.custom_colors } else { signals };
        ui.add_enabled_ui(custom, |ui| {
            for (color, name, about, words) in [
                (&mut shown.quiet, "Quiet sound", "Meter, left part", "meter normal"),
                (&mut shown.good, "Good level", "Meter, middle part", "meter warning"),
                (&mut shown.loud, "Too loud", "Meter, right part", "meter error"),
                (&mut shown.selected, "Selected source", "Outline", "border selection"),
                (&mut shown.hovered, "Source under the mouse", "Outline", "border hover"),
                (&mut shown.cropped, "Cropped edge", "Outline", "border crop"),
            ] {
                row_also(ui, c, name, about, words, |ui| {
                    ui.color_edit_button_srgb(color);
                });
            }
        });
        if custom {
            u.custom_colors = shown;
        }
        note(ui, c, "OLED Black and Paper, on the Themes page, have the strongest contrast between text and background.");
    });
    section(ui, c, "Motion", |ui| {
        row(ui, c, "Animations", "Turn off if movement bothers you", |ui| {
            toggle(ui, c, &mut u.animations, "Animations");
        });
    });
}
