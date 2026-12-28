//! Sound settings: devices, tracks, monitoring and meters.

use crate::lang::t;
use super::{
    app::Studio,
    settings::choose,
    settings_keys,
    theme::Palette,
    widgets::{self, Kind, bold, icons, note, row, row_also, section, segmented, toggle},
};
use crate::{
    audio::device,
    hotkeys::Action,
    model::{AudioChannel, CHANNEL_NAMES, CHANNELS, Decay, TRACKS, Talk, TrackLayout},
};
use egui::{ComboBox, DragValue, Role, TextEdit, Ui, WidgetInfo, vec2};

type Devices = [(String, String)];

const TITLES: [&str; CHANNELS] =
    ["Desktop audio", "Microphone", "Desktop audio 2", "Microphone 2", "Microphone 3", "Microphone 4"];
const RATES: [(u32, &str); 6] =
    [(96, "96 kbps"), (128, "128 kbps"), (160, "160 kbps"), (192, "192 kbps"), (256, "256 kbps"), (320, "320 kbps")];

fn device_picker(ui: &mut Ui, id: &str, list: &Devices, value: &mut Option<String>) {
    let name = match value {
        None => "Default device",
        Some(v) => list.iter().find(|d| d.0 == *v).map_or("Disconnected device", |d| d.1.as_str()),
    };
    widgets::combo(ComboBox::from_id_salt(id).width(300.0).truncate().selected_text(&*t(&name)), ui, |ui| {
        ui.selectable_value(value, None, &*t("Default device"));
        for (id, name) in list {
            ui.selectable_value(value, Some(id.clone()), name);
        }
    });
}

pub fn show(ui: &mut Ui, s: &mut Studio, c: &Palette, free: bool) {
    if s.devices.is_none() {
        s.devices = Some((device::list(device::Kind::Desktop), device::list(device::Kind::Mic)));
    }
    let devices = s.devices.clone().unwrap();
    for i in 0..CHANNELS {
        if i < 2 || s.settings.audio.channels[i].enabled {
            section(ui, c, TITLES[i], |ui| channel(ui, s, c, free, i, &devices));
        }
    }
    let spare = |mic| (2..CHANNELS).find(|i| CHANNEL_NAMES[*i].1 == mic && !s.settings.audio.channels[*i].enabled);
    let (desktop, mic) = (spare(false), spare(true));
    if (desktop.is_some() || mic.is_some()) && !widgets::searching() {
        ui.add_enabled_ui(free, |ui| {
            ui.horizontal(|ui| {
                for (slot, text) in [(mic, "Add a microphone"), (desktop, "Add desktop audio")] {
                    let Some(i) = slot else { continue };
                    if widgets::button(ui, c, Some(icons::ADD), text, Kind::Normal).clicked() {
                        s.settings.audio.channels[i].enabled = true;
                    }
                }
            });
        });
        ui.add_space(14.0);
    }
    tracks(ui, s, c, free);
    let a = &mut s.settings.audio;
    section(ui, c, "Listening and meters", |ui| {
        let about = "Where channels with \"Hear yourself\" play";
        row_also(ui, c, "Listen on", about, "monitoring device", |ui| {
            device_picker(ui, "monitor device", &devices.0, &mut a.monitor_device);
        });
        row_also(ui, c, "Stay loud during calls", "Stops Windows from turning this playback down", "ducking", |ui| {
            toggle(ui, c, &mut a.no_ducking, "Stay loud during calls");
        });
        row_also(ui, c, "Meters fall", "", "decay rate", |ui| {
            segmented(ui, c, &mut a.meter_decay, &[(Decay::Fast, "Fast"), (Decay::Medium, "Medium"), (Decay::Slow, "Slow")]);
        });
        let about = "True peak also catches what happens between samples, for slightly more processor use";
        row_also(ui, c, "Meters show", about, "peak meter type sample", |ui| {
            segmented(ui, c, &mut a.true_peak, &[(false, "Sample peak"), (true, "True peak")]);
        });
    });
}

fn channel(ui: &mut Ui, s: &mut Studio, c: &Palette, free: bool, i: usize, devices: &(Vec<(String, String)>, Vec<(String, String)>)) {
    let mic = CHANNEL_NAMES[i].1;
    let title = TITLES[i];
    let ch: &mut AudioChannel = &mut s.settings.audio.channels[i];
    ui.add_enabled_ui(free, |ui| {
        let label = format!("Record {}", title.to_lowercase());
        row(ui, c, &label, if mic { "" } else { "Games, music and calls" }, |ui| {
            toggle(ui, c, &mut ch.enabled, &label);
        });
        row(ui, c, "Device", "", |ui| {
            device_picker(ui, title, if mic { &devices.1 } else { &devices.0 }, &mut ch.device);
        });
    });
    // Search finds the options of the first microphone even while it is off.
    if !ch.enabled && !(widgets::searching() && i == 1) {
        return;
    }
    if mic {
        row(ui, c, "Noise suppression", "Removes fans, hum and keyboard noise", |ui| {
            toggle(ui, c, &mut ch.noise_suppression, "Noise suppression");
        });
        let about = "Plays it on your headphones. If that device is also recorded as desktop audio, your voice is in twice.";
        row_also(ui, c, "Hear yourself", about, "monitor", |ui| {
            toggle(ui, c, &mut ch.monitor, "Hear yourself");
        });
    }
    row_also(ui, c, "When it is heard", "", "push to talk mute", |ui| {
        let options = [(Talk::Always, "Always"), (Talk::PushToTalk, "Hold to talk"), (Talk::PushToMute, "Hold to mute")];
        segmented(ui, c, &mut ch.talk, &options);
    });
    if ch.talk != Talk::Always {
        row_also(ui, c, "Wait after letting go", "Keeps the end of a word", "delay push to talk", |ui| {
            ui.add(DragValue::new(&mut ch.talk_delay_ms).range(0..=2000).speed(5.0).suffix(" ms"));
        });
        settings_keys::binding(ui, s, c, Action::Talk(i), "Key to hold");
    }
}

fn tracks(ui: &mut Ui, s: &mut Studio, c: &Palette, free: bool) {
    let a = &mut s.settings.audio;
    section(ui, c, "Tracks and sound quality", |ui| {
        ui.add_enabled_ui(free, |ui| {
            let about = match a.layout {
                TrackLayout::Mixed => "One track with everything in it",
                TrackLayout::Separate => "The full mix first, then each device by itself for editing",
                TrackLayout::Custom => "You choose what goes where",
            };
            row_also(ui, c, "Tracks", about, "audio tracks separate", |ui| {
                let options =
                    [(TrackLayout::Mixed, "One"), (TrackLayout::Separate, "Separate"), (TrackLayout::Custom, "Custom")];
                segmented(ui, c, &mut a.layout, &options);
            });
            if a.layout == TrackLayout::Custom {
                if !widgets::searching() {
                    grid(ui, a, c);
                }
            } else {
                row(ui, c, "Audio bitrate", "320 kbps takes about 140 MB per hour", |ui| {
                    choose(ui, "Audio bitrate", 130.0, &mut a.bitrate_kbps, &RATES);
                });
            }
            row_also(ui, c, "Sample rate", "48 kHz suits video. 44.1 kHz is for music work.", "khz hz", |ui| {
                segmented(ui, c, &mut a.sample_rate, &[(44_100, "44.1 kHz"), (48_000, "48 kHz")]);
            });
            row_also(ui, c, "Mono", "The same sound in both ears", "channels stereo", |ui| {
                toggle(ui, c, &mut a.mono, "Mono");
            });
        });
        let first = "Most players only play the first track. Editors show them all.";
        if a.plan().len() > 1 {
            note(ui, c, first);
        }
    });
}

fn grid(ui: &mut Ui, a: &mut crate::model::AudioSettings, c: &Palette) {
    let on: Vec<usize> = a.enabled().collect();
    for t in 0..TRACKS {
        ui.horizontal_wrapped(|ui| {
            ui.set_min_height(36.0);
            let used = on.iter().any(|i| a.channels[*i].tracks >> t & 1 == 1);
            let ink = if used { c.text } else { c.muted };
            let number = egui::RichText::new((t + 1).to_string()).font(bold(14.0)).color(ink);
            ui.add_sized([14.0, 24.0], egui::Label::new(number));
            let hint = format!("Track {}", t + 1);
            let name = TextEdit::singleline(&mut a.tracks[t].name).hint_text(crate::lang::t(&hint).into_owned()).desired_width(120.0);
            let r = ui.add(name.margin(vec2(10.0, 7.0)));
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, format!("Name of track {}", t + 1)));
            choose(ui, &format!("Bitrate of track {}", t + 1), 84.0, &mut a.tracks[t].kbps, &RATES);
            for i in &on {
                let set = a.channels[*i].tracks >> t & 1 == 1;
                if widgets::chip(ui, c, CHANNEL_NAMES[*i].0, set).clicked() {
                    a.channels[*i].tracks ^= 1 << t;
                }
            }
        });
    }
    ui.add_space(8.0);
}
