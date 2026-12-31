//! Drives the real interface and engine without a visible window, finding controls by their
//! accessible names, the way a screen reader would.

use super::{
    app::{Page, Sent, Studio, fonts, layout, style},
    render::{Level, Renderer},
    settings::{SECTIONS, Section},
    settings_keys::Capture,
    theme::{self, THEMES},
};
use crate::{
    engine::{Command, Engine, Event as News},
    gpu::Gpu,
    hotkeys::Action,
    model::{
        AudioChannel, Codec, ColorPreset, Corner, DockSize, IconSet, Typeface, UiSettings, Item, Layout, Project, Quality, Rate, Service, Settings, SourceKind, Split, Talk,
        TrackLayout, Transform,
    },
    mux::mp4::{AudioTrack, Mp4Writer, VideoTrack},
    stream::{
        Status,
        rtmp::{AUDIO, Message, VIDEO},
        server::{Rules, Server},
    },
};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
    core::w,
};

const SIZE: (f32, f32) = (1320.0, 860.0);

struct Rig {
    ctx: egui::Context,
    s: Studio,
    engine: Engine,
    renderer: Renderer,
    hwnd: windows::Win32::Foundation::HWND,
    time: f64,
    nodes: Vec<(String, Rect)>,
    /// Names of switches and chips.
    switches: Vec<(String, Rect)>,
    size: (f32, f32),
    /// Pixels per point.
    scale: f32,
    /// Whether the last frame asked for another one right away.
    restless: bool,
    sent: Sent,
    news: Vec<String>,
    saved: Vec<PathBuf>,
}

impl Rig {
    fn new(change: impl FnOnce(&mut Project, &mut Settings)) -> Self {
        let mut project = Project::default();
        project.scene_mut().items.clear();
        let mut settings = Settings::default();
        settings.audio.channels[1].enabled = false;
        change(&mut project, &mut settings);
        let gpu = Gpu::new().unwrap();
        let engine = Engine::start(&gpu, settings.clone(), project.scene().clone(), || {});
        let hwnd = unsafe {
            let none = WINDOW_EX_STYLE(0);
            CreateWindowExW(none, w!("STATIC"), None, WS_POPUP, 0, 0, 1320, 860, None, None, None, None).unwrap()
        };
        let renderer = Renderer::new(&gpu, hwnd.0 as isize, (SIZE.0 as u32, SIZE.1 as u32)).unwrap();
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts(Default::default()));
        ctx.enable_accesskit();
        let sent = Sent::new(&project, &settings);
        let s = Studio::new(project, settings, engine.shared.clone(), Default::default(), Arc::new(|| {}));
        engine.send(Command::Preview(Some(60)));
        let mut rig = Self {
            ctx,
            s,
            engine,
            renderer,
            hwnd,
            time: 0.0,
            nodes: Vec::new(),
            switches: Vec::new(),
            size: SIZE,
            scale: 1.0,
            restless: false,
            sent,
            news: Vec::new(),
            saved: Vec::new(),
        };
        rig.settle();
        rig
    }

    fn frame(&mut self, events: Vec<Event>) {
        for e in std::mem::take(&mut *self.engine.shared.events.lock()) {
            self.news.push(format!("{e:?}"));
            if let News::RecordingSaved { path, .. } | News::ReplaySaved(path) = &e {
                self.saved.push(path.clone());
            }
            self.s.event(e);
        }
        self.s.stats = self.engine.shared.stats.lock().clone();
        self.s.items = self.engine.shared.items.lock().clone();
        self.s.palette = theme::dressed(&self.s.settings.ui);
        self.ctx.set_global_style(style(&self.s.palette, self.s.settings.ui.animations));
        self.time += 0.05;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.size.0, self.size.1))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.scale);
        let s = &mut self.s;
        let mut out = self.ctx.run_ui(input, |ui| layout(ui, s));
        self.restless = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == Duration::ZERO;
        if let Some(update) = out.platform_output.accesskit_update.take() {
            let place = |n: &egui::accesskit::Node| {
                let b = n.bounds()?;
                Some(Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)))
            };
            let switch = |n: &egui::accesskit::Node| n.role() == egui::accesskit::Role::CheckBox && !n.is_disabled();
            let switches = update.nodes.iter().filter(|(_, n)| switch(n));
            self.switches = switches.filter_map(|(_, n)| Some((n.label()?.to_string(), place(n)?))).collect();
            self.nodes = update
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let at = place(n)?;
                    Some((n.label().or(n.value())?.to_string(), at))
                })
                .collect();
        }
        let mut deltas = std::mem::take(&mut out.textures_delta);
        for (id, list) in &deltas.set {
            for d in list {
                self.renderer.set_texture(*id, d).unwrap();
            }
        }
        deltas.clear();
        let primitives = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        self.renderer.set_geometry(primitives, out.pixels_per_point).unwrap();
        let engine = &self.engine;
        self.s.sync(&mut self.sent, |c| engine.send(c));
    }

    fn resize(&mut self, size: (f32, f32), scale: f32) {
        (self.size, self.scale) = (size, scale);
        self.renderer.resize(((size.0 * scale) as u32, (size.1 * scale) as u32)).unwrap();
        self.settle();
    }

    fn picture(&mut self) -> Vec<u8> {
        self.renderer.snapshot(&self.engine.shared, &Default::default(), self.s.palette.bg0).unwrap()
    }

    /// Lets animations finish.
    fn settle(&mut self) {
        for _ in 0..8 {
            self.frame(vec![]);
        }
    }

    /// Runs real time until something becomes true.
    fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out: {what}; news {:?}", self.news);
            std::thread::sleep(Duration::from_millis(15));
            self.frame(vec![]);
        }
    }

    fn find(&self, name: &str) -> Rect {
        // In lists, the lowest one.
        let found = self.nodes.iter().filter(|n| n.0 == name).max_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        found.unwrap_or_else(|| panic!("no '{name}' among {:?}", self.nodes)).1
    }

    fn has(&self, name: &str) -> bool {
        self.nodes.iter().any(|n| n.0 == name)
    }

    fn press(&mut self, at: Pos2, button: PointerButton) {
        self.frame(vec![Event::PointerMoved(at)]);
        let e = |pressed| Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![e(true)]);
        self.frame(vec![e(false)]);
        self.settle();
    }

    fn click(&mut self, name: &str) {
        self.press(self.find(name).center(), PointerButton::Primary);
    }

    fn right_click(&mut self, name: &str) {
        self.press(self.find(name).left_center() + vec2(60.0, 0.0), PointerButton::Secondary);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let e = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![e(from, true)]);
        for i in 1..=8 {
            self.frame(vec![Event::PointerMoved(from + (to - from) * i as f32 / 8.0)]);
        }
        self.frame(vec![e(to, false)]);
        self.settle();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let e = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![Event::ModifiersChanged(modifiers), e(true)]);
        self.frame(vec![e(false), Event::ModifiersChanged(Modifiers::NONE)]);
        self.settle();
    }

    fn scroll(&mut self, by: f32) {
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, by),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos2(1290.0, 600.0)), wheel]);
        for _ in 0..12 {
            self.frame(vec![]);
        }
    }

    /// A canvas position on screen.
    fn on_canvas(&self, x: f32, y: f32) -> Pos2 {
        let area = self.find("Preview");
        let (w, h) = (self.s.project.canvas.0 as f32, self.s.project.canvas.1 as f32);
        let scale = ((area.width() - 18.0) / w).min((area.height() - 18.0) / h);
        area.center() + vec2(x - w / 2.0, y - h / 2.0) * scale
    }

    fn save(&mut self, name: &str) {
        let Ok(dir) = std::env::var("KESTREL_SHOTS") else { return };
        std::thread::sleep(Duration::from_millis(60));
        let mut levels = [Level::default(); crate::model::CHANNELS];
        levels[0] = Level { level: 0.78, peak: 0.86 };
        let px = self.renderer.snapshot(&self.engine.shared, &levels, self.s.palette.bg0).unwrap();
        let (w, h) = ((self.size.0 * self.scale) as u32, (self.size.1 * self.scale) as u32);
        let mut out = b"BM".to_vec();
        for v in [54 + px.len() as u32, 0, 54, 40, w, h.wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        out.extend(&px);
        std::fs::write(PathBuf::from(dir).join(format!("{name}.bmp")), out).unwrap();
    }

    fn items(&self) -> &[Item] {
        &self.s.project.scene().items
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn block(p: &mut Project, name: &str, color: [u8; 4], at: [f32; 4]) -> u64 {
    let id = p.add_item(name, SourceKind::Color { color });
    let i = p.item_mut(id).unwrap();
    i.layout = Layout::Free;
    i.transform = Transform { x: at[0], y: at[1], w: at[2], h: at[3], ..Default::default() };
    id
}

fn demo(p: &mut Project) {
    p.scene_mut().name = "Gameplay".into();
    block(p, "Backdrop", [22, 70, 128, 255], [0.0, 0.0, 1920.0, 1080.0]);
    block(p, "Box", [240, 150, 40, 255], [200.0, 500.0, 640.0, 360.0]);
    let title =
        SourceKind::Text { text: "Kestrel".into(), font: "Segoe UI".into(), size: 160.0, color: [255; 4], bold: true };
    p.add_item("Title", title);
    p.add_item("Game", SourceKind::Game);
}

#[test]
fn sources_can_be_added_and_undone() {
    let mut r = Rig::new(|_, _| {});
    r.click("Add source");
    r.click("Color");
    assert!(r.s.editor.is_some());
    r.click("Add");
    assert!(r.s.editor.is_none());
    assert_eq!(r.items().len(), 1);
    assert_eq!(r.s.selected, Some(r.items()[0].id));
    r.click("Add source");
    r.click("Game");
    assert_eq!(r.items().len(), 2, "a game needs no dialog");
    r.key(Key::Z, Modifiers::CTRL);
    assert_eq!(r.items().len(), 1);
    r.key(Key::Y, Modifiers::CTRL);
    assert_eq!(r.items().len(), 2);
    r.click("Add source");
    r.click("Text");
    r.click("Cancel");
    assert_eq!(r.items().len(), 2);
}

#[test]
fn preview_moves_and_resizes() {
    let mut r = Rig::new(|p, _| {
        block(p, "Box", [255, 0, 0, 255], [400.0, 300.0, 400.0, 200.0]);
    });
    let (a, b) = (r.on_canvas(600.0, 400.0), r.on_canvas(730.0, 490.0));
    r.drag(a, b);
    let t = r.items()[0].transform;
    assert!((t.x - 530.0).abs() < 4.0 && (t.y - 390.0).abs() < 4.0, "moved to {t:?}");
    let (a, b) = (r.on_canvas(t.x + t.w, t.y + t.h), r.on_canvas(t.x + t.w * 1.5, t.y + t.h * 1.5));
    r.drag(a, b);
    let t2 = r.items()[0].transform;
    assert!((t2.w - 600.0).abs() < 8.0 && (t2.h - 300.0).abs() < 8.0, "resized to {t2:?}");
    assert!((t2.x - t.x).abs() < 1.0);
    r.click("Undo (Ctrl+Z)");
    assert_eq!(r.items()[0].transform, t, "a drag is one step");
    r.click("Undo (Ctrl+Z)");
    assert_eq!(r.items()[0].transform.x, 400.0);
}

#[test]
fn source_list_hides_locks_renames_and_removes() {
    let mut r = Rig::new(|p, _| {
        block(p, "Under", [255, 0, 0, 255], [0.0, 0.0, 900.0, 900.0]);
        block(p, "Over", [0, 255, 0, 255], [0.0, 0.0, 900.0, 900.0]);
    });
    r.click("Hide");
    assert!(!r.items()[0].visible, "the last row is the bottom item");
    r.click("Lock in place");
    assert!(r.items()[0].locked);
    let (from, to) = (r.find("Over").left_center(), r.find("Under").left_center());
    r.drag(from + vec2(80.0, 0.0), to + vec2(80.0, 6.0));
    assert_eq!(r.items()[0].name, "Over", "dragging reorders");
    r.right_click("Over");
    r.click("Rename");
    r.key(Key::A, Modifiers::COMMAND);
    r.frame(vec![Event::Text("Fresh".into())]);
    r.key(Key::Enter, Modifiers::NONE);
    assert!(r.items().iter().any(|i| i.name == "Fresh"), "{:?}", r.items());
    r.right_click("Fresh");
    r.click("Remove");
    assert_eq!(r.items().len(), 1);
}

#[test]
fn scenes_can_be_added_and_switched() {
    let mut r = Rig::new(|p, _| {
        block(p, "Box", [255, 0, 0, 255], [0.0, 0.0, 900.0, 900.0]);
    });
    r.click("Add scene");
    r.key(Key::Enter, Modifiers::NONE);
    assert_eq!(r.s.project.scenes.len(), 2);
    assert!(r.items().is_empty());
    let first = r.s.project.scenes[0].name.clone();
    r.click(&first);
    assert_eq!(r.items().len(), 1);
}

#[test]
fn studio_mode_keeps_changes_private_until_taken() {
    let mut r = Rig::new(|p, s| {
        block(p, "Red", [255, 0, 0, 255], [0.0, 0.0, 1920.0, 1080.0]);
        p.add_scene("Blue scene");
        block(p, "Blue", [0, 0, 255, 255], [0.0, 0.0, 1920.0, 1080.0]);
        s.transition.ms = 1500;
    });
    // The middle pixel of what viewers see, and of the preview.
    let pixel = |r: &Rig, stage: bool| {
        let shared = &r.engine.shared;
        let canvas = if stage { shared.stage.lock() } else { shared.canvas.lock() };
        let texture = canvas.as_ref().map(|c| c.view.clone());
        texture.map(|t| r.renderer.pixel(&t, (960, 540)))
    };
    let (first, second) = (r.s.project.scenes[0].name.clone(), "Blue scene");
    r.wait("blue", |r| pixel(r, false) == Some([255, 0, 0, 255]));
    assert_eq!(pixel(&r, true), None, "no second canvas until it is needed");
    r.click("Studio mode: prepare a scene before viewers see it");
    assert!(r.s.on_air.is_some());
    r.wait("stage", |r| pixel(r, true) == Some([255, 0, 0, 255]));
    r.click(&first);
    r.wait("red preview", |r| pixel(r, true) == Some([0, 0, 255, 255]));
    assert_eq!(pixel(&r, false), Some([255, 0, 0, 255]), "viewers still see the other scene");
    r.save("studio-mode");
    r.click("Go on air");
    // Halfway through the fade, both are visible.
    r.wait("fade", |r| pixel(r, false).is_some_and(|p| p[0] > 40 && p[2] > 40));
    r.save("studio-mode-fade");
    r.wait("red", |r| pixel(r, false) == Some([0, 0, 255, 255]));
    assert_eq!(r.s.project.scene().name, second, "swapped");
    // A hotkey goes straight to viewers.
    r.s.settings.transition.kind = crate::model::TransitionKind::Cut;
    let blue = r.s.project.scenes[1].id;
    r.s.act(Action::Scene(blue), true);
    r.wait("cut", |r| pixel(r, false) == Some([255, 0, 0, 255]));
    r.click(&first);
    r.click("Studio mode: prepare a scene before viewers see it");
    assert!(r.s.on_air.is_none());
    assert_eq!(r.s.project.scene().name, second, "what viewers see stays");
    r.wait("second canvas goes", |r| pixel(r, true).is_none());
}

/// Alone, because the language applies to everything in the process.
#[test]
#[ignore]
fn speaks_other_languages() {
    for (language, name) in crate::lang::ALL {
        crate::lang::choose(*language);
        let mut r = Rig::new(|_, _| {});
        r.settle();
        r.save(&format!("lang-{name}-studio"));
        r.s.page = Page::Themes;
        r.settle();
        r.s.page = Page::Settings;
        for (section, title, ..) in super::settings::SECTIONS {
            r.s.section = section;
            r.settle();
            r.save(&format!("lang-{name}-{title}"));
        }
    }
    crate::lang::choose(crate::model::Language::English);
    println!("MISSED {:#?}", crate::lang::MISSED.lock());
}

#[test]
fn defaults_and_video_settings() {
    let mut r = Rig::new(|p, _| {
        block(p, "Box", [255, 0, 0, 255], [0.0, 0.0, 960.0, 540.0]);
    });
    let v = &r.s.settings.video;
    assert_eq!((v.width, v.height, v.fps.num / v.fps.den), (1920, 1080, 60));
    assert!(!r.s.settings.replay.enabled);
    r.click("Settings");
    r.click("4K");
    assert_eq!(r.s.project.canvas, (3840, 2160));
    assert_eq!(r.items()[0].transform.w, 1920.0, "the layout scales along");
    r.click("60 fps");
    r.click("120 fps");
    assert_eq!(r.s.settings.video.fps.num / r.s.settings.video.fps.den, 120);
    r.click("Replay buffer");
    r.click("Use the replay buffer");
    assert!(r.s.settings.replay.enabled);
}

#[test]
fn hotkeys_are_captured_once() {
    let mut r = Rig::new(|_, _| {});
    r.click("Settings");
    r.click("Hotkeys");
    let old = r.s.settings.hotkeys.first(Action::Record).to_string();
    r.click(&old);
    assert_eq!(r.s.capturing, Some(Capture::Set(Action::Record, Some(old.clone()))));
    r.key(Key::F8, Modifiers::CTRL | Modifiers::ALT);
    assert_eq!(r.s.capturing, None);
    assert_eq!(r.s.settings.hotkeys.get(Action::Record), ["Ctrl+Alt+F8"]);
    assert_eq!(r.s.settings.hotkeys.first(Action::SaveReplay), "", "one combination, one action");
}

/// Flips every switch on every page and checks that each one changes a setting and flips back.
#[test]
fn every_switch_does_something() {
    let mut r = Rig::new(|_, s| {
        s.audio.channels[0].enabled = false;
        s.audio.layout = TrackLayout::Custom;
        s.video.quality = Quality::Custom;
        s.replay.enabled = true;
    });
    r.size.1 = 3200.0;
    r.s.fine_tuning = true;
    r.click("Settings");
    let mut seen = 0;
    for (_, name, ..) in SECTIONS {
        r.click(name);
        for (switch, _) in r.switches.clone() {
            // This one is about the page, not a setting.
            if switch == "Show encoder details" {
                continue;
            }
            // Switches move as others show and hide rows.
            let flip = |r: &mut Rig| {
                let at = r.switches.iter().find(|s| s.0 == switch).unwrap_or_else(|| panic!("{switch}")).1;
                r.press(at.center(), PointerButton::Primary);
            };
            let before = r.s.settings.clone();
            flip(&mut r);
            assert!(r.s.settings != before, "{name}: {switch} does nothing");
            flip(&mut r);
            if name != "Files" {
                assert!(r.s.settings == before, "{name}: {switch} does not switch back");
            }
            seen += 1;
        }
    }
    assert!(seen > 30, "only {seen}");
}

#[test]
fn search_finds_settings_by_plain_and_technical_names() {
    let mut r = Rig::new(|_, _| {});
    r.click("Settings");
    for (query, found) in [
        ("cqp", "Custom"),
        ("lookahead", "Look-ahead"),
        ("ducking", "Stay loud during calls"),
        ("process priority", "Importance to Windows"),
        ("automatic file splitting", "By length"),
        ("noise", "Noise suppression"),
    ] {
        r.s.search = query.into();
        r.settle();
        assert!(r.has(found), "{query}: {:?}", r.nodes);
        assert!(!r.has("4K"), "{query} still shows everything");
    }
    r.s.search = "zebra".into();
    r.settle();
    assert!(r.has("Nothing matches"));
    r.click("Clear search");
    assert!(r.has("4K"));
}

#[test]
fn quality_modes_and_colors_can_be_chosen() {
    let mut r = Rig::new(|_, _| {});
    r.click("Settings");
    r.click("Custom");
    r.click("Bitrate mode");
    r.click("Fixed quality (CQP)");
    assert_eq!(r.s.settings.video.rate(), Rate::Fixed);
    r.click("Accessibility");
    r.click("Colors");
    r.click("High contrast");
    assert_eq!(r.s.settings.ui.colors, ColorPreset::HighContrast);
    assert_eq!(r.s.signals().quiet, [0, 255, 0]);
    r.click("Colors");
    r.click("My own");
    assert_eq!(r.s.settings.ui.custom_colors.quiet, [0, 255, 0], "starts from what was shown");
}

#[test]
fn hotkeys_act() {
    let mut r = Rig::new(|p, s| {
        block(p, "Box", [255, 0, 0, 255], [0.0, 0.0, 900.0, 900.0]);
        p.add_scene("Second");
        s.audio.channels[1].talk = Talk::PushToTalk;
    });
    let (first, item) = (r.s.project.scenes[0].id, r.s.project.scenes[0].items[0].id);
    r.s.act(Action::Scene(first), true);
    assert_eq!(r.s.project.active, first);
    r.s.act(Action::Item(item), true);
    assert!(!r.items()[0].visible);
    r.s.act(Action::Mute(1), true);
    assert!(r.s.settings.audio.channels[1].muted);
    r.s.act(Action::Mute(1), true);
    r.settle();
    let mic = r.engine.shared.channels[1].clone();
    let start = Instant::now();
    while !mic.gated() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(mic.gated());
    r.s.act(Action::Talk(1), true);
    assert!(!mic.gated());
    r.s.act(Action::ToggleReplay, true);
    assert!(r.s.settings.replay.enabled);
    r.s.act(Action::TogglePreview, true);
    r.settle();
    r.click("Turn it on");
    assert!(r.s.settings.ui.preview);
}

#[test]
fn splits_marks_and_takes_screenshots() {
    let dir = std::env::temp_dir().join(format!("kestrel-ui-split-{}", std::process::id()));
    let folder = dir.clone();
    let mut r = Rig::new(move |p, s| {
        demo(p);
        s.output.folder = Some(folder);
        s.ui.confirm_stop = true;
    });
    r.click("Start recording");
    r.wait("recording", |r| r.s.stats.recording && r.s.stats.seconds > 0.6);
    r.click("Add a chapter marker");
    r.click("Continue in a new file");
    r.wait("second file", |r| r.s.stats.parts == 2 && r.s.stats.seconds > 1.6);
    r.wait("first file", |r| r.news.iter().any(|n| n.starts_with("PartSaved")));
    r.click("Take a screenshot");
    r.wait("screenshot", |r| r.news.iter().any(|n| n.starts_with("ScreenshotSaved")));
    let title = r.items()[1].id;
    r.s.commands.push(Command::Screenshot(Some(title)));
    r.wait("source", |r| r.news.iter().filter(|n| n.starts_with("ScreenshotSaved")).count() == 2);
    r.click("Stop recording");
    assert!(r.s.confirm_stop && r.s.stats.recording);
    r.click("Stop");
    r.wait("file", |r| r.saved.len() == 1);
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).collect();
    names.sort();
    let count = |e: &str| names.iter().filter(|n| n.extension().is_some_and(|x| x == e)).count();
    assert_eq!((count("mp4"), count("png")), (2, 2), "{names:?}");
    assert!(!r.news.iter().any(|n| n.starts_with("Error")), "{:?}", r.news);
    drop(r);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn records_pauses_and_saves_replays() {
    let dir = std::env::temp_dir().join(format!("kestrel-ui-{}", std::process::id()));
    let folder = dir.clone();
    let mut r = Rig::new(move |p, s| {
        demo(p);
        s.output.folder = Some(folder);
        s.replay.enabled = true;
    });
    r.click("Start recording");
    r.wait("recording", |r| r.s.stats.recording && r.s.stats.seconds > 0.6);
    r.save("recording");
    r.click("Pause");
    r.wait("pause", |r| r.s.stats.paused);
    let held = r.s.stats.seconds;
    std::thread::sleep(Duration::from_millis(400));
    r.frame(vec![]);
    assert!((r.s.stats.seconds - held).abs() < 0.05, "time stands still while paused");
    r.click("Resume");
    r.wait("resume", |r| !r.s.stats.paused && r.s.stats.seconds > held + 0.4);
    r.click("Save replay");
    r.wait("replay", |r| r.saved.len() == 1);
    r.s.confirm_quit = true;
    r.settle();
    r.save("quit");
    r.click("Keep recording");
    r.click("Stop recording");
    r.wait("file", |r| r.saved.len() == 2);
    r.settle();
    r.save("saved");
    for f in &r.saved {
        assert!(std::fs::metadata(f).unwrap().len() > 10_000, "{f:?}");
    }
    drop(r);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Turns what a server received into a file, the way a streaming service would.
fn write_stream(messages: &[Message], s: &Settings, path: &std::path::Path) {
    let v = s.stream.video(&s.video);
    let start_codes = |mut d: &[u8]| {
        let mut out = Vec::new();
        while let Some((n, rest)) = d.split_first_chunk::<4>() {
            let (nal, rest) = rest.split_at(u32::from_be_bytes(*n) as usize);
            out.extend([0, 0, 0, 1]);
            out.extend(nal);
            d = rest;
        }
        out
    };
    // Header arrays: H.264 has counts before both lists, HEVC a list of lists.
    let sets = |d: &[u8]| {
        let (mut out, mut at) = (Vec::new(), if v.codec == Codec::H264 { 5 } else { 23 });
        let mut take = |at: &mut usize| {
            let n = u16::from_be_bytes([d[*at], d[*at + 1]]) as usize;
            out.extend([0, 0, 0, 1]);
            out.extend(&d[*at + 2..*at + 2 + n]);
            *at += 2 + n;
        };
        for _ in 0..if v.codec == Codec::H264 { 2 } else { d[22] } {
            at += if v.codec == Codec::H264 { 1 } else { 3 };
            take(&mut at);
        }
        out
    };
    let skip = 5 + 3 * (v.codec == Codec::Hevc) as usize;
    let head = messages.iter().find(|m| m.kind == VIDEO).unwrap();
    let head = sets(&head.data[5..]);
    let audio = AudioTrack { name: "Stream".into(), bitrate: 160_000, rate: 48_000 };
    let video = VideoTrack::new(&v, &head).unwrap();
    let mut w = Mp4Writer::create(std::fs::File::create(path).unwrap(), video, vec![audio]).unwrap();
    for m in messages {
        let time = m.time as i64 * 10_000;
        if m.kind == VIDEO && m.data[1] == 1 || m.kind == VIDEO && m.data[0] & 0x8f == 0x81 {
            let shift = i32::from_be_bytes([0, m.data[skip - 3], m.data[skip - 2], m.data[skip - 1]]) as i64 * 10_000;
            let key = m.data[0] >> 4 & 7 == 1;
            let data = [if key { head.clone() } else { vec![] }, start_codes(&m.data[skip..])].concat();
            w.write_video(&data, time + shift, time, key).unwrap();
        } else if m.kind == AUDIO && m.data[1] == 1 {
            w.write_audio(0, &m.data[2..], time).unwrap();
        }
    }
    w.finalize().unwrap();
}

#[test]
fn goes_live_and_records_along() {
    let server = Server::start(Rules { key: Some("made-up".into()), ..Default::default() });
    let dir = std::env::temp_dir().join(format!("kestrel-ui-live-{}", std::process::id()));
    let (folder, url) = (dir.clone(), server.url.clone());
    let mut r = Rig::new(move |p, s| {
        demo(p);
        s.output.folder = Some(folder);
        s.stream.service = Service::Custom;
        s.stream.servers.insert(Service::Custom, url);
        s.stream.record_too = true;
        s.stream.keep_recording = false;
        s.stream.size = (1280, 720);
        if std::env::var_os("KESTREL_HEVC").is_some() {
            s.stream.codec = Codec::Hevc;
        }
    });
    r.click("Settings");
    r.click("Streaming");
    r.click("Stream key");
    r.frame(vec![Event::Text("made-up".into())]);
    r.settle();
    assert_eq!(r.s.settings.stream.key(), "made-up");
    assert!(!serde_json::to_string(&r.s.settings).unwrap().contains("made-up"), "keys are never saved readable");
    assert!(!r.has("made-up"), "nor shown");
    r.click("Studio");
    assert!(r.s.stream_key.is_none());
    // Something has to move, or every frame would be the same.
    let id = r.items()[1].id;
    let live = |r: &Rig| r.s.stats.stream.as_ref().is_some_and(|l| l.status == Status::Live && l.frames > 0);
    r.click("Go live");
    r.wait("live", live);
    assert!(r.s.stats.recording);
    for n in 0..100 {
        r.s.project.item_mut(id).unwrap().transform.x = 200.0 + n as f32 * 8.0;
        r.frame(vec![]);
        std::thread::sleep(Duration::from_millis(15));
    }
    r.wait("two seconds", |r| r.s.stats.stream.as_ref().unwrap().frames > 130);
    r.save("live");
    r.click("End the stream");
    r.save("end-stream");
    r.click("End stream");
    r.wait("end", |r| r.news.iter().any(|n| n == "StreamEnded(None)") && r.saved.len() == 1);
    assert!(!r.news.iter().any(|n| n.starts_with("Error")), "{:?}", r.news);
    std::thread::sleep(Duration::from_millis(50));
    let v = &server.visits.lock()[0];
    assert!(v.goodbye);
    let video: Vec<_> = v.messages.iter().filter(|m| m.kind == VIDEO).collect();
    let steps: Vec<_> = video[1..].windows(2).map(|w| w[1].time - w[0].time).collect();
    assert!(steps.iter().all(|s| (16..=17).contains(s)), "frames are missing: {steps:?}");
    let sound = v.messages.iter().filter(|m| m.kind == AUDIO).count();
    assert!(sound * 1024 / 48 + 300 > steps.len() * 16, "{sound} sound packets for {} frames", steps.len());
    if let Ok(to) = std::env::var("KESTREL_STREAM") {
        write_stream(&v.messages, &r.s.settings, to.as_ref());
    }
    drop(r);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn going_live_needs_a_key_and_failures_are_explained() {
    let server = Server::start(Rules { key: Some("right".into()), ..Default::default() });
    let mut r = Rig::new(|p, s| {
        demo(p);
        s.stream.servers.insert(Service::Twitch, server.url.clone());
        s.stream.confirm_start = true;
        s.stream.reconnect = false;
    });
    r.click("Go live");
    assert_eq!((r.s.page, r.s.section), (Page::Settings, Section::Stream));
    r.click("Stream key");
    r.frame(vec![Event::Text("wrong".into())]);
    r.settle();
    r.click("Studio");
    r.click("Go live");
    assert!(r.s.stats.stream.is_none(), "asks first");
    r.click("Go live now");
    r.wait("refusal", |r| r.news.iter().any(|n| n.contains("unknown name (key)")));
    r.settle();
    assert!(r.has("Go live"), "ready to try again");
}

/// Lays out every page in every theme. With KESTREL_SHOTS set to a folder, saves pictures too.
#[test]
fn every_theme_draws_every_page() {
    let mut r = Rig::new(|p, _| demo(p));
    r.wait("sources", |r| r.s.items.len() == 4);
    r.click("Themes");
    r.save("themes");
    for t in THEMES {
        r.s.settings.ui.theme = t.name.into();
        let slug = t.name.replace(' ', "-").to_lowercase();
        r.s.page = Page::Studio;
        r.s.selected = Some(r.items()[1].id);
        r.settle();
        assert!(r.has("Start recording"));
        r.save(&format!("studio-{slug}"));
        r.click("Add source");
        r.save(&format!("menu-{slug}"));
        r.click("Text");
        r.save(&format!("dialog-{slug}"));
        r.click("Cancel");
        r.s.page = Page::Settings;
        r.settle();
        r.save(&format!("settings-{slug}"));
    }
    r.s.settings.ui.theme = THEMES[0].name.into();
    r.s.fine_tuning = true;
    r.s.settings.video.quality = Quality::Custom;
    r.s.settings.audio.layout = TrackLayout::Custom;
    r.s.settings.audio.channels[1] = AudioChannel { talk: Talk::PushToTalk, ..Default::default() };
    r.s.settings.audio.channels[3].enabled = true;
    r.s.settings.output.split = Split::Time;
    for (section, name, ..) in SECTIONS {
        r.click(name);
        assert_eq!(r.s.section, section);
        let slug = name.replace(' ', "-").to_lowercase();
        r.save(&format!("page-{slug}"));
        for n in 2..=4 {
            r.scroll(-700.0);
            r.save(&format!("page-{slug}-{n}"));
        }
        r.scroll(9000.0);
    }
    r.s.search = "bitrate".into();
    r.settle();
    r.save("page-search");
    r.s.search.clear();
    r.settle();
    r.s.settings.ui.show_stats = true;
    r.click("Studio");
    r.click("Add source");
    r.save("menu");
    r.click("Text");
    r.save("dialog");
}

#[test]
fn every_theme_comes_to_rest() {
    let mut r = Rig::new(|p, _| demo(p));
    r.wait("sources", |r| r.s.items.len() == 4);
    for t in THEMES {
        r.s.settings.ui.theme = t.name.into();
        for page in ["Themes", "Settings", "Studio"] {
            let at = r.find(page).center();
            r.frame(vec![Event::PointerMoved(at)]);
            let e = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            r.frame(vec![e(true)]);
            r.frame(vec![e(false)]);
            assert!(r.restless, "{page} arrives at once in {}", t.name);
            r.settle();
            r.settle();
            assert!(!r.restless, "{page} keeps moving in {}", t.name);
        }
    }
}

#[test]
fn nothing_moves_with_animations_off() {
    let mut r = Rig::new(|p, _| demo(p));
    r.s.settings.ui.animations = false;
    r.settle();
    for t in ["Xbox 360", "Dusk"] {
        r.s.settings.ui.theme = t.into();
        r.click("Studio");
        r.frame(vec![Event::PointerMoved(pos2(700.0, 300.0))]);
        r.frame(vec![]);
        r.s.page = Page::Settings;
        // The first frame only learns of the change, the second must already show all of it.
        r.frame(vec![]);
        r.frame(vec![]);
        let first = r.picture();
        r.settle();
        assert!(first == r.picture(), "{t} still moved");
    }
}

#[test]
fn the_old_picture_fades_into_the_new_one() {
    let mut r = Rig::new(|_, s| s.ui.theme = "Paper".into());
    let old = r.picture();
    let bg = r.s.palette.bg0;
    r.renderer.keep(&r.engine.shared, &Default::default(), bg).unwrap();
    r.s.settings.ui.theme = "OLED Black".into();
    r.settle();
    r.renderer.fade(1.0);
    assert!(r.picture() == old, "starts as it was");
    let at = |p: &[u8]| p[4 * (1320 * 500 + 60)] as i32;
    r.renderer.fade(0.5);
    let half = at(&r.picture());
    r.renderer.fade(0.0);
    let new = r.picture();
    assert!((half - (at(&old) + at(&new)) / 2).abs() <= 2, "{} {half} {}", at(&old), at(&new));
    assert!(new != old);
    r.renderer.fade(1.0);
    assert!(r.picture() == new, "a finished fade does not come back");
}

/// The smallest window, on ordinary and sharp screens.
#[test]
fn small_windows_and_sharp_screens_fit() {
    let mut r = Rig::new(|p, _| demo(p));
    r.wait("sources", |r| r.s.items.len() == 4);
    for t in ["Xbox 360", "Windows 7", "Dusk"] {
        r.s.settings.ui.theme = t.into();
        let slug = t.replace(' ', "-").to_lowercase();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            r.s.page = Page::Studio;
            r.resize((980.0, 640.0), scale);
            let window = Rect::from_min_size(Pos2::ZERO, vec2(980.0, 640.0));
            for name in ["Studio", "Themes", "Settings", "Start recording", "Save replay", "Go live", "Add source"] {
                assert!(window.contains_rect(r.find(name)), "{name} leaves the window in {t}: {:?}", r.find(name));
            }
            let nav = [r.find("Studio"), r.find("Themes"), r.find("Settings")];
            assert!(nav[0].bottom() <= nav[1].top() && nav[1].bottom() <= nav[2].top());
            r.save(&format!("small-{slug}-{scale}"));
        }
    }
}

#[test]
fn the_replay_buffer_starts_over_after_a_save_and_when_full() {
    let mut r = Rig::new(|p, s| {
        demo(p);
        s.replay.enabled = true;
        s.replay.seconds = 5;
        s.output.folder = Some(std::env::temp_dir().join("kestrel test replay reset"));
    });
    r.wait("three seconds", |r| r.s.stats.replay_seconds > 3.0);
    let before = r.s.stats.replay_seconds;
    r.click("Save replay");
    r.wait("a clip", |r| !r.saved.is_empty());
    r.wait("a fresh start", |r| r.s.stats.replay_seconds < before - 1.5);
    // Then it fills up, and starts over by itself instead of staying full.
    r.wait("nearly full", |r| r.s.stats.replay_seconds > 4.0);
    r.wait("a fresh start when full", |r| r.s.stats.replay_seconds < 1.5);
    // Renaming clips is no reason to lose what is there.
    r.wait("two seconds", |r| r.s.stats.replay_seconds > 2.0);
    r.s.settings.replay.prefix = "Clip ".into();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(600) {
        std::thread::sleep(Duration::from_millis(15));
        r.frame(vec![]);
        assert!(r.s.stats.replay_seconds > 1.8, "lost the buffer");
    }
    let _ = std::fs::remove_file(&r.saved[0]);
}

#[test]
fn a_countdown_runs_before_recording_and_can_be_cancelled() {
    let mut r = Rig::new(|p, s| {
        demo(p);
        s.ui.countdown = 1;
        s.ui.confirm_stop = false;
        s.output.folder = Some(std::env::temp_dir().join("kestrel test countdown"));
    });
    r.click("Start recording");
    assert!(r.has("Cancel the countdown") && !r.s.stats.recording);
    r.click("Cancel the countdown");
    assert!(r.has("Start recording") && r.s.countdown.is_none());
    r.click("Start recording");
    r.wait("recording", |r| r.s.stats.recording && r.s.stats.seconds > 0.6);
    r.click("Stop recording");
    r.wait("a file", |r| !r.saved.is_empty());
    let _ = std::fs::remove_file(&r.saved[0]);
}

#[test]
fn the_layout_can_be_changed() {
    let mut r = Rig::new(|p, _| demo(p));
    r.wait("sources", |r| r.s.items.len() == 4);
    assert!(r.find("Settings").center().x < 100.0);
    r.s.settings.ui.nav_right = true;
    r.s.settings.ui.show_scenes = false;
    r.settle();
    assert!(r.find("Settings").center().x > 1200.0);
    assert!(!r.has("Add scene") && r.has("Add source") && r.has("Audio settings"));
    r.save("layout-right");
    (r.s.settings.ui.show_sources, r.s.settings.ui.show_mixer, r.s.settings.ui.nav_labels) = (false, false, false);
    r.settle();
    assert!(!r.has("Add source") && r.has("Start recording"));
    r.save("layout-bare");
    r.s.settings.ui = UiSettings { theme: "Windows 7".into(), nav_labels: false, ..Default::default() };
    for (dock, notices) in [(DockSize::Small, Corner::BottomLeft), (DockSize::Tall, Corner::TopLeft)] {
        (r.s.settings.ui.dock, r.s.settings.ui.notices) = (dock, notices);
        r.resize((980.0, 640.0), 1.0);
        r.s.event(News::Error("Something to read".into()));
        r.settle();
        let window = Rect::from_min_size(Pos2::ZERO, vec2(980.0, 640.0));
        for name in ["Start recording", "Save replay", "Go live", "Dismiss"] {
            assert!(window.contains_rect(r.find(name)), "{name} leaves the window with {dock:?}");
        }
        r.save(&format!("layout-{dock:?}").to_lowercase());
    }
}

#[test]
fn looks_can_be_customized() {
    let mut r = Rig::new(|p, _| demo(p));
    r.wait("sources", |r| r.s.items.len() == 4);
    r.click("Themes");
    r.click("Light");
    assert!(r.has("Porcelain") && !r.has("Obsidian"));
    r.save("themes-light");
    r.click("Customize");
    r.save("customize");
    r.click("Duotone");
    assert_eq!(r.s.palette.look.icons, IconSet::Duotone);
    r.click("Round");
    assert_eq!(r.s.palette.look.corner, 16.0);
    r.save("customize-round");
    r.scroll(-900.0);
    r.save("customize-2");
    r.s.page = Page::Studio;
    for (face, name) in Typeface::ALL {
        let f = fonts(face);
        assert!(f.font_data.contains_key("regular") && f.font_data.contains_key("bold"), "{name}");
        r.ctx.set_fonts(f);
        r.settle();
        r.save(&format!("font-{face:?}").to_lowercase());
    }
}

#[test]
fn ctrl_plus_and_minus_change_the_size() {
    let mut r = Rig::new(|_, _| {});
    r.key(Key::Minus, Modifiers::COMMAND);
    assert_eq!(r.s.settings.ui.scale, 90);
    r.key(Key::Plus, Modifiers::COMMAND);
    r.key(Key::Plus, Modifiers::COMMAND);
    assert_eq!(r.s.settings.ui.scale, 110);
    r.key(Key::Num0, Modifiers::COMMAND);
    assert_eq!(r.s.settings.ui.scale, 100);
}
