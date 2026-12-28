//! Streaming settings: where to, how it looks, and what happens when the line is bad.

use crate::lang::t as tr;
use super::{
    app::{self, Studio},
    settings::{choose, mbps},
    theme::Palette,
    widgets::{self, Kind, icon_button, icons, note, row, row_also, section, segmented, toggle},
};
use crate::{
    encode::nvenc,
    model::{Codec, RESOLUTIONS, Service, TRACKS, TrackLayout},
    stream::{rtmp::Network, secret},
};
use egui::{ComboBox, DragValue, Role, TextEdit, Ui, WidgetInfo, vec2};

pub fn show(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    ui.add_enabled_ui(s.stats.stream.is_none(), |ui| {
        place(ui, s, c);
        picture(ui, s, c);
    });
    starting(ui, s, c);
    ui.add_enabled_ui(s.stats.stream.is_none(), |ui| {
        connection(ui, s, c);
        details(ui, s, c);
    });
}

fn place(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let service = s.settings.stream.service;
    // The readable key lives only while this page is open.
    if s.stream_key.as_ref().is_none_or(|k| k.0 != service) {
        s.stream_key = Some((service, s.settings.stream.key()));
    }
    let info = service.info();
    section(ui, c, "Where to", |ui| {
        row_also(ui, c, "Service", "", "twitch youtube kick facebook restream custom", |ui| {
            let options = Service::ALL.map(|s| (s, s.info().name));
            choose(ui, "Service", 180.0, &mut s.settings.stream.service, &options);
        });
        let about = match service {
            Service::Custom => "If the server asks for one",
            _ => "Like a password for your channel. Saved encrypted, on this PC only.",
        };
        row_also(ui, c, "Stream key", about, "password", |ui| {
            let (_, key) = s.stream_key.as_mut().unwrap();
            let (glyph, tip) = if s.show_key { (icons::HIDE, "Hide the key") } else { (icons::SHOW, "Show the key") };
            if icon_button(ui, c, glyph, tip, false).clicked() {
                s.show_key = !s.show_key;
            }
            let field = TextEdit::singleline(key).password(!s.show_key).hint_text(tr("Paste it here").into_owned()).desired_width(230.0);
            let r = ui.add(field.margin(vec2(10.0, 7.0)));
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, ui.is_enabled(), "Stream key"));
            if r.changed() {
                let hidden = secret::hide(key.trim());
                let keys = &mut s.settings.stream.keys;
                if hidden.is_empty() { keys.remove(&service) } else { keys.insert(service, hidden) };
            }
        });
        if !info.key_page.is_empty() {
            let title = format!("Where to find it on {}", info.name);
            row(ui, c, &title, "Opens the right page in your browser", |ui| {
                if widgets::button(ui, c, None, "Get the key", Kind::Normal).clicked() {
                    app::open_page(info.key_page);
                }
            });
        }
        let server = s.settings.stream.servers.entry(service).or_default();
        let (about, hint) = match (service, info.url) {
            (_, "") => ("Copy it from the service. It begins with rtmp:// or rtmps://", "rtmps://"),
            (_, _) => ("Leave it empty to use the usual one", "Automatic"),
        };
        row_also(ui, c, "Server", about, "url address ingest rtmp rtmps", |ui| {
            let r = ui.add(TextEdit::singleline(server).hint_text(tr(hint).into_owned()).desired_width(300.0).margin(vec2(10.0, 7.0)));
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, ui.is_enabled(), "Server"));
        });
        if server.is_empty() {
            s.settings.stream.servers.remove(&service);
        }
    });
}

fn picture(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let v = s.settings.video.clone();
    let tracks: Vec<(Option<usize>, String)> = (0..TRACKS)
        .filter(|t| s.settings.audio.enabled().any(|i| s.settings.audio.channels[i].tracks >> t & 1 == 1))
        .map(|t| {
            let name = &s.settings.audio.tracks[t].name;
            (Some(t), if name.is_empty() { format!("Track {}", t + 1) } else { name.clone() })
        })
        .collect();
    let custom = s.settings.audio.layout == TrackLayout::Custom;
    let t = &mut s.settings.stream;
    let info = t.service.info();
    section(ui, c, "Picture and sound", |ui| {
        row_also(ui, c, "Stream size", "Smaller needs less bandwidth", "resolution rescale output 720p 1080p", |ui| {
            let name = |size: (u32, u32)| match size {
                (0, 0) => format!("Same as the video ({}p)", v.height),
                (w, h) => format!("{w} x {h}"),
            };
            let same_shape = |w: u32, h: u32| (w as u64 * v.height as u64).abs_diff(h as u64 * v.width as u64) * 100 < w as u64 * v.height as u64;
            let smaller = [(854, 480), (1280, 720), (1600, 900)];
            let mut sizes: Vec<_> = RESOLUTIONS.iter().map(|r| (r.0, r.1)).chain(smaller).collect();
            sizes.retain(|(w, h)| *w < v.width && same_shape(*w, *h));
            sizes.sort();
            sizes.dedup();
            let r = widgets::combo(ComboBox::from_id_salt("stream size").width(210.0).selected_text(&*tr(&name(t.size))), ui, |ui| {
                ui.selectable_value(&mut t.size, (0, 0), &*tr(&name((0, 0))));
                for size in sizes.into_iter().rev() {
                    ui.selectable_value(&mut t.size, size, name(size));
                }
            });
            r.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), "Stream size"));
        });
        let about = format!("{} takes up to {:.0} Mbps. Stay well below your upload speed.", info.name, info.max_kbps as f32 / 1000.0);
        let about = if t.service == Service::Custom { "Stay well below your upload speed" } else { &about };
        row_also(ui, c, "Stream bitrate", about, "kbps", |ui| mbps(ui, &mut t.kbps, 100.0));
        if t.kbps > info.max_kbps {
            note(ui, c, &format!("This is more than {} accepts, so the stream may be cut off.", info.name));
        }
        if info.hevc {
            row_also(ui, c, "Stream format", "HEVC looks better at the same bitrate, if the service takes it", "h264 hevc codec encoder", |ui| {
                segmented(ui, c, &mut t.codec, &[(Codec::H264, "H.264"), (Codec::Hevc, "HEVC")]);
            });
        }
        row_also(ui, c, "Stream sound", "", "audio bitrate", |ui| {
            let options = [(96, "96 kbps"), (128, "128 kbps"), (160, "160 kbps"), (192, "192 kbps"), (256, "256 kbps"), (320, "320 kbps")];
            choose(ui, "Stream sound", 130.0, &mut t.audio_kbps, &options);
        });
        if t.audio_kbps > info.max_audio_kbps {
            note(ui, c, &format!("{} recommends {} kbps at most.", info.name, info.max_audio_kbps));
        }
        if custom || widgets::searching() {
            row_also(ui, c, "Viewers hear", "One of your tracks, for example without the music", "audio track", |ui| {
                let mut options: Vec<(Option<usize>, &str)> = vec![(None, "Everything")];
                options.extend(tracks.iter().map(|(t, n)| (*t, n.as_str())));
                choose(ui, "Viewers hear", 160.0, &mut t.track, &options);
            });
        }
        if v.fps.as_f64() > 60.5 {
            let half = v.fps.as_f64() / 2.0;
            note(ui, c, &format!("Services take 60 fps at most, so the stream gets every other frame, {half:.0} fps. Recordings keep all of them."));
        }
    });
}

fn starting(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let t = &mut s.settings.stream;
    section(ui, c, "When you go live", |ui| {
        row_also(ui, c, "Record at the same time", "With its own quality, from the Video page", "automatically record when streaming", |ui| {
            toggle(ui, c, &mut t.record_too, "Record at the same time");
        });
        ui.add_enabled_ui(t.record_too, |ui| {
            row_also(ui, c, "Keep recording afterwards", "Off, the recording ends together with the stream", "keep recording when stream stops", |ui| {
                toggle(ui, c, &mut t.keep_recording, "Keep recording afterwards");
            });
        });
        row_also(ui, c, "Replay buffer while live", "Turns it on just for the stream", "automatically start replay buffer", |ui| {
            toggle(ui, c, &mut t.replay_too, "Replay buffer while live");
        });
        row_also(ui, c, "Ask before going live", "", "confirm confirmation dialog", |ui| {
            toggle(ui, c, &mut t.confirm_start, "Ask before going live");
        });
        row_also(ui, c, "Ask before ending the stream", "", "confirm confirmation dialog", |ui| {
            toggle(ui, c, &mut t.confirm_stop, "Ask before ending the stream");
        });
    });
}

fn connection(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let t = &mut s.settings.stream;
    section(ui, c, "Connection", |ui| {
        let about = "Lowers the bitrate while your line is slow, and raises it again after";
        row_also(ui, c, "Adapt to the connection", about, "dynamic bitrate congestion", |ui| {
            toggle(ui, c, &mut t.adapt, "Adapt to the connection");
        });
        row_also(ui, c, "Reconnect by itself", "If the connection drops", "automatic", |ui| {
            toggle(ui, c, &mut t.reconnect, "Reconnect by itself");
        });
        ui.add_enabled_ui(t.reconnect, |ui| {
            row_also(ui, c, "First try after", "Waits longer after each failed try, up to a minute", "retry delay", |ui| {
                ui.add(DragValue::new(&mut t.retry_seconds).range(1..=60).speed(0.1).suffix(" s"));
            });
            row_also(ui, c, "Give up after", "", "maximum retries", |ui| {
                ui.add(DragValue::new(&mut t.retries).range(1..=10_000).speed(0.2).suffix(" tries"));
            });
        });
        row_also(ui, c, "Stream delay", "Viewers see everything later, so nobody can snipe you", "seconds", |ui| {
            ui.add(DragValue::new(&mut t.delay_seconds).range(0..=1800).speed(0.2).custom_formatter(|n, _| {
                if n < 0.5 { "Off".into() } else { format!("{n:.0} s") }
            }));
        });
        if t.delay_seconds > 0 {
            let mb = (t.kbps + t.audio_kbps) as f64 * t.delay_seconds as f64 / 8000.0;
            note(ui, c, &format!("Holds about {mb:.0} MB in memory while live."));
        }
        row_also(ui, c, "Connect over", "Only change this if connecting fails", "ip family ipv4 ipv6 network", |ui| {
            segmented(ui, c, &mut t.network, &[(Network::Any, "Automatic"), (Network::V4, "IPv4"), (Network::V6, "IPv6")]);
        });
    });
}

fn details(ui: &mut Ui, s: &mut Studio, c: &Palette) {
    let open = s.fine_tuning || widgets::searching();
    let t = &mut s.settings.stream;
    section(ui, c, "Stream encoder", |ui| {
        row(ui, c, "Show stream encoder details", "The defaults suit every service", |ui| {
            toggle(ui, c, &mut s.fine_tuning, "Show encoder details");
        });
        if !open {
            return;
        }
        ui.add_enabled_ui(nvenc::available(), |ui| {
            row_also(ui, c, "Stream effort", "More effort looks better, but keeps the encoder busier", "preset p1 p5 p7", |ui| {
                let options = [
                    (1, "P1, fastest"),
                    (2, "P2"),
                    (3, "P3"),
                    (4, "P4, balanced"),
                    (5, "P5"),
                    (6, "P6"),
                    (7, "P7, best looking"),
                ];
                choose(ui, "Stream effort", 170.0, &mut t.preset, &options);
            });
            row_also(ui, c, "Stream look-ahead", "Plans 16 frames ahead. Adds a quarter of a second of delay.", "lookahead", |ui| {
                toggle(ui, c, &mut t.look_ahead, "Stream look-ahead");
            });
            row_also(ui, c, "Stream B-frames", "Better picture at the same bitrate", "bframes", |ui| {
                segmented(ui, c, &mut t.b_frames, &[(0, "0"), (1, "1"), (2, "2"), (3, "3"), (4, "4")]);
            });
        });
        row_also(ui, c, "Stream keyframe every", "Services ask for 2 seconds", "interval gop", |ui| {
            ui.add(DragValue::new(&mut t.keyframe_seconds).range(1..=10).speed(0.05).suffix(" s"));
        });
        if nvenc::available() {
            super::settings::extra_options(ui, c, "More stream encoder options", &mut t.extra);
        }
    });
}
