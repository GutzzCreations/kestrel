//! Global hotkeys. A small thread sleeps until one is pressed.
//!
//! Combinations with Ctrl or Alt and function keys are registered with Windows, which costs
//! nothing while waiting. Single keys, mouse buttons and push-to-talk keys are watched instead, so
//! they still reach the game and we also learn when they are let go.

use crate::model::{CHANNEL_NAMES, HotkeyFocus, Hotkeys, Project, Settings, Talk};
use parking_lot::Mutex;
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Record,
    Pause,
    Split,
    Marker,
    SaveReplay,
    ToggleReplay,
    Stream,
    /// Puts the scene being prepared on the air.
    Take,
    StudioMode,
    Screenshot,
    ScreenshotSource,
    TogglePreview,
    ResetStats,
    Scene(u64),
    /// Shows or hides an item of any scene.
    Item(u64),
    Mute(usize),
    /// Held to talk, or to stay quiet, depending on the channel.
    Talk(usize),
}

const SIMPLE: [(Action, &str, &str, &str); 13] = [
    (Action::Record, "record", "Recording", "Start or stop recording"),
    (Action::Pause, "pause", "Recording", "Pause or resume"),
    (Action::Split, "split", "Recording", "Continue in a new file"),
    (Action::Marker, "marker", "Recording", "Add a chapter marker"),
    (Action::SaveReplay, "save-replay", "Replay buffer", "Save replay"),
    (Action::ToggleReplay, "toggle-replay", "Replay buffer", "Turn the replay buffer on or off"),
    (Action::Stream, "stream", "Streaming", "Go live or end the stream"),
    (Action::Take, "take", "Studio mode", "Put the preview on the air"),
    (Action::StudioMode, "studio-mode", "Studio mode", "Turn studio mode on or off"),
    (Action::Screenshot, "screenshot", "Pictures and preview", "Take a screenshot"),
    (Action::ScreenshotSource, "screenshot-source", "Pictures and preview", "Screenshot the selected source"),
    (Action::TogglePreview, "preview", "Pictures and preview", "Turn the preview on or off"),
    (Action::ResetStats, "reset-stats", "Pictures and preview", "Reset the statistics"),
];

impl Action {
    /// The name it is saved under.
    pub fn id(self) -> String {
        match self {
            Self::Scene(n) => format!("scene:{n}"),
            Self::Item(n) => format!("item:{n}"),
            Self::Mute(n) => format!("mute:{n}"),
            Self::Talk(n) => format!("talk:{n}"),
            _ => SIMPLE.iter().find(|s| s.0 == self).unwrap().1.into(),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        if let Some((kind, n)) = id.split_once(':') {
            let n: u64 = n.parse().ok()?;
            let channel = (n < CHANNEL_NAMES.len() as u64).then_some(n as usize);
            return match kind {
                "scene" => Some(Self::Scene(n)),
                "item" => Some(Self::Item(n)),
                "mute" => channel.map(Self::Mute),
                "talk" => channel.map(Self::Talk),
                _ => None,
            };
        }
        SIMPLE.iter().find(|s| s.1 == id).map(|s| s.0)
    }
}

/// Every action that exists right now, as group, action and description.
pub fn actions(p: &Project, s: &Settings) -> Vec<(String, Action, String)> {
    let mut out: Vec<_> = SIMPLE.iter().map(|a| (a.2.to_string(), a.0, a.3.to_string())).collect();
    for (i, (name, _)) in CHANNEL_NAMES.iter().enumerate() {
        let c = &s.audio.channels[i];
        if c.enabled {
            out.push(("Sound".into(), Action::Mute(i), format!("Mute or unmute {name}")));
            match c.talk {
                Talk::Always => {}
                Talk::PushToTalk => out.push(("Sound".into(), Action::Talk(i), format!("Hold to talk: {name}"))),
                Talk::PushToMute => out.push(("Sound".into(), Action::Talk(i), format!("Hold to mute: {name}"))),
            }
        }
    }
    for scene in &p.scenes {
        out.push(("Switch scene".into(), Action::Scene(scene.id), format!("Go to {}", scene.name)));
    }
    for scene in &p.scenes {
        for i in scene.items.iter().rev() {
            let group = format!("Sources in {}", scene.name);
            out.push((group, Action::Item(i.id), format!("Show or hide {}", i.name)));
        }
    }
    out
}

impl Hotkeys {
    pub fn get(&self, a: Action) -> &[String] {
        self.0.get(&a.id()).map_or(&[], |v| v.as_slice())
    }

    /// The first combination, for tooltips.
    pub fn first(&self, a: Action) -> &str {
        self.get(a).first().map_or("", |s| s.as_str())
    }

    /// Gives an action another combination, taking it from whichever action had it.
    pub fn add(&mut self, a: Action, keys: String) {
        self.remove(&keys);
        self.0.entry(a.id()).or_default().push(keys);
    }

    pub fn remove(&mut self, keys: &str) {
        self.0.values_mut().for_each(|v| v.retain(|k| k != keys));
        self.0.retain(|_, v| !v.is_empty());
    }

    pub fn clear(&mut self, a: Action) {
        self.0.remove(&a.id());
    }

    /// Back to what a new installation has, for one action.
    pub fn reset(&mut self, a: Action) {
        self.clear(a);
        for keys in Self::default().get(a) {
            self.add(a, keys.clone());
        }
    }
}

const NAMED: &[(&str, u16)] = &[
    ("Insert", 0x2d),
    ("Delete", 0x2e),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Space", 0x20),
    ("Backspace", 0x08),
    ("Enter", 0x0d),
    ("Tab", 0x09),
    ("Middle mouse", 0x04),
    ("Mouse 4", 0x05),
    ("Mouse 5", 0x06),
];

/// Punctuation, which sits on different keys in different countries.
const MARKS: &[(&str, char, u16)] = &[
    ("Comma", ',', 0xbc),
    ("Period", '.', 0xbe),
    ("Minus", '-', 0xbd),
    ("Plus", '+', 0xbb),
    ("Equals", '=', 0xbb),
    ("Semicolon", ';', 0xba),
    ("Slash", '/', 0xbf),
    ("Backtick", '`', 0xc0),
    ("OpenBracket", '[', 0xdb),
    ("Backslash", '\\', 0xdc),
    ("CloseBracket", ']', 0xdd),
    ("Quote", '\'', 0xde),
];

/// Parses text such as `Ctrl+Alt+F9` into modifier flags and a virtual key code.
pub fn parse(text: &str) -> Option<(u32, u16)> {
    let mut mods = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part {
            "Ctrl" => mods |= MOD_CONTROL.0,
            "Alt" => mods |= MOD_ALT.0,
            "Shift" => mods |= MOD_SHIFT.0,
            _ if key.is_some() => return None,
            k => key = Some(key_code(k)?),
        }
    }
    Some((mods, key?))
}

/// Whether the key also types something, so it would go off while writing in any app.
pub fn is_typing_key(text: &str) -> bool {
    parse(text).is_some_and(|(mods, key)| {
        mods & (MOD_CONTROL.0 | MOD_ALT.0) == 0 && !(0x70..=0x87).contains(&key) && !(0x04..=0x06).contains(&key)
    })
}

fn key_code(k: &str) -> Option<u16> {
    if let [c] = k.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return Some(c.to_ascii_uppercase() as u16);
    }
    if let Some(n) = k.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then_some(0x6f + n);
    }
    if let Some((_, mark, usual)) = MARKS.iter().find(|m| m.0 == k) {
        let found = unsafe { VkKeyScanW(*mark as u16) };
        return Some(if found == -1 { *usual } else { found as u16 & 0xff });
    }
    NAMED.iter().find(|n| n.0 == k).map(|n| n.1)
}

/// Builds hotkey text from a key press inside the app, if the key is usable.
pub fn from_egui(key: egui::Key, m: egui::Modifiers) -> Option<String> {
    let name = match key {
        egui::Key::ArrowLeft => "Left",
        egui::Key::ArrowRight => "Right",
        egui::Key::ArrowUp => "Up",
        egui::Key::ArrowDown => "Down",
        k => k.name(),
    };
    with_modifiers(name, m)
}

/// The same for a mouse button. The first two stay reserved for clicking.
pub fn from_button(b: egui::PointerButton, m: egui::Modifiers) -> Option<String> {
    let name = match b {
        egui::PointerButton::Middle => "Middle mouse",
        egui::PointerButton::Extra1 => "Mouse 4",
        egui::PointerButton::Extra2 => "Mouse 5",
        _ => return None,
    };
    with_modifiers(name, m)
}

fn with_modifiers(name: &str, m: egui::Modifiers) -> Option<String> {
    let mut text = String::new();
    for (on, label) in [(m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            text += label;
        }
    }
    text += name;
    parse(&text).map(|_| text)
}

pub struct Listener {
    thread_id: u32,
    wanted: Arc<Mutex<(Hotkeys, HotkeyFocus)>>,
    /// Combinations Windows refused, usually because another app owns them.
    pub refused: Arc<Mutex<BTreeSet<String>>>,
    /// Set while the user types in one of our text fields, where single keys must not act.
    pub typing: Arc<AtomicBool>,
}

const RELOAD: u32 = WM_APP + 1;
/// How often watched keys are looked at, in milliseconds.
const WATCH: u32 = 15;

struct Bound {
    action: Action,
    mods: u32,
    key: u16,
    typing: bool,
    down: bool,
}

impl Listener {
    /// `pressed` gets each action with `true`. Push-to-talk also reports letting go, as `false`.
    pub fn start(keys: Hotkeys, focus: HotkeyFocus, pressed: impl Fn(Action, bool) + Send + 'static) -> Self {
        let wanted = Arc::new(Mutex::new((keys, focus)));
        let refused = Arc::new(Mutex::new(BTreeSet::new()));
        let typing = Arc::new(AtomicBool::new(false));
        let (w, r, t) = (wanted.clone(), refused.clone(), typing.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("hotkeys".into())
            .stack_size(128 * 1024)
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                // Creates this thread's message queue before anyone posts to it.
                let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
                let _ = tx.send(GetCurrentThreadId());
                let (mut registered, mut watched) = (Vec::new(), Vec::new());
                let mut timer = 0;
                let mut focus = focus;
                let mut load = |registered: &mut Vec<Action>, watched: &mut Vec<Bound>, focus: &mut HotkeyFocus| {
                    // Keys held during a change would otherwise never be let go.
                    for b in watched.iter().filter(|b| b.down && matches!(b.action, Action::Talk(_))) {
                        pressed(b.action, false);
                    }
                    let want = w.lock().clone();
                    *focus = want.1;
                    *r.lock() = register(&want.0, want.1, registered, watched);
                    if !watched.is_empty() && timer == 0 {
                        timer = SetTimer(None, 0, WATCH, None);
                    } else if watched.is_empty() && timer != 0 {
                        let _ = KillTimer(None, timer);
                        timer = 0;
                    }
                };
                load(&mut registered, &mut watched, &mut focus);
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    match msg.message {
                        WM_HOTKEY if allowed(focus) => {
                            if let Some(a) = registered.get(msg.wParam.0) {
                                pressed(*a, true);
                            }
                        }
                        WM_TIMER => watch(&mut watched, focus, t.load(Relaxed), &pressed),
                        RELOAD => load(&mut registered, &mut watched, &mut focus),
                        _ => {}
                    }
                }
            })
            .expect("spawn hotkey thread");
        Self { thread_id: rx.recv().unwrap_or(0), wanted, refused, typing }
    }

    pub fn update(&self, keys: &Hotkeys, focus: HotkeyFocus) {
        *self.wanted.lock() = (keys.clone(), focus);
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, RELOAD, WPARAM(0), LPARAM(0));
        }
    }
}

fn in_front() -> bool {
    let mut process = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
        process == GetCurrentProcessId()
    }
}

fn allowed(focus: HotkeyFocus) -> bool {
    match focus {
        HotkeyFocus::Always => true,
        HotkeyFocus::NotInKestrel => !in_front(),
        HotkeyFocus::OnlyInKestrel => in_front(),
    }
}

fn is_down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

fn watch(watched: &mut [Bound], focus: HotkeyFocus, typing: bool, pressed: &impl Fn(Action, bool)) {
    let held = [(VK_CONTROL, MOD_CONTROL), (VK_MENU, MOD_ALT), (VK_SHIFT, MOD_SHIFT)];
    let mods = held.iter().filter(|(k, _)| is_down(k.0)).fold(0, |m, (_, f)| m | f.0);
    for b in watched {
        let talk = matches!(b.action, Action::Talk(_));
        // Someone talking may well be holding Shift to run at the same time.
        let fits = if talk { mods & b.mods == b.mods } else { mods == b.mods };
        let down = is_down(b.key) && (fits || b.down);
        if down == b.down {
            continue;
        }
        b.down = down;
        if !down {
            if talk {
                pressed(b.action, false);
            }
        } else if allowed(focus) && !(typing && b.typing && in_front()) {
            pressed(b.action, true);
        }
    }
}

/// Splits hotkeys into those Windows announces and those we watch. Returns the refused ones.
/// Windows takes registered combinations away from every other app, so with a focus rule all are watched.
unsafe fn register(
    keys: &Hotkeys,
    focus: HotkeyFocus,
    registered: &mut Vec<Action>,
    watched: &mut Vec<Bound>,
) -> BTreeSet<String> {
    let mut refused = BTreeSet::new();
    for i in 0..registered.len() {
        let _ = unsafe { UnregisterHotKey(None, i as i32) };
    }
    registered.clear();
    watched.clear();
    for (id, list) in &keys.0 {
        let Some(action) = Action::parse(id) else { continue };
        for text in list {
            let Some((mods, key)) = parse(text) else {
                refused.insert(text.clone());
                continue;
            };
            let typing = is_typing_key(text);
            let shared = typing || focus != HotkeyFocus::Always || (0x04..=0x06).contains(&key);
            if shared || matches!(action, Action::Talk(_)) {
                // Whatever is held right now was the press that set the hotkey.
                watched.push(Bound { action, mods, key, typing, down: is_down(key) });
                continue;
            }
            let flags = HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT;
            match unsafe { RegisterHotKey(None, registered.len() as i32, flags, key as u32) } {
                Ok(()) => registered.push(action),
                Err(_) => {
                    refused.insert(text.clone());
                }
            }
        }
    }
    refused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_rejects() {
        assert_eq!(parse("Ctrl+Alt+F9"), Some((MOD_CONTROL.0 | MOD_ALT.0, 0x78)));
        assert_eq!(parse("F13"), Some((0, 0x7c)));
        assert_eq!(parse("Ctrl+m"), Some((MOD_CONTROL.0, 0x4d)));
        assert_eq!(parse("Mouse 4"), Some((0, 5)));
        assert!(parse("Comma").is_some());
        for bad in ["", "Ctrl", "Ctrl+A+B", "F25", "Ctrl+Nope"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        for typing in ["M", "Shift+M", "Comma", "Space"] {
            assert!(is_typing_key(typing), "{typing}");
        }
        for safe in ["Ctrl+M", "F9", "Shift+F9", "Mouse 5"] {
            assert!(!is_typing_key(safe), "{safe}");
        }
    }

    #[test]
    fn captured_keys_round_trip_and_defaults_are_valid() {
        let m = egui::Modifiers { ctrl: true, shift: true, ..Default::default() };
        assert_eq!(from_egui(egui::Key::F9, m).unwrap(), "Ctrl+Shift+F9");
        for k in [egui::Key::ArrowUp, egui::Key::PageDown, egui::Key::Num5, egui::Key::Q, egui::Key::Space] {
            assert!(from_egui(k, m).is_some(), "{k:?}");
        }
        for (name, ..) in MARKS {
            let key = egui::Key::ALL.iter().find(|k| k.name() == *name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(from_egui(*key, Default::default()).unwrap(), *name);
        }
        assert_eq!(from_button(egui::PointerButton::Extra1, Default::default()).unwrap(), "Mouse 4");
        assert_eq!(from_button(egui::PointerButton::Primary, Default::default()), None);
        let d = Hotkeys::default();
        assert!(d.0.iter().all(|(a, k)| Action::parse(a).is_some() && k.iter().all(|k| parse(k).is_some())));
    }

    #[test]
    fn actions_are_saved_by_name() {
        let mut p = Project::default();
        p.add_item("Cam", crate::model::SourceKind::Color { color: [0; 4] });
        let mut s = Settings::default();
        s.audio.channels[1].talk = Talk::PushToTalk;
        let all = actions(&p, &s);
        assert!(all.iter().all(|a| Action::parse(&a.1.id()) == Some(a.1)));
        assert!(all.iter().any(|a| a.1 == Action::Talk(1)));
        assert_eq!(Action::parse("mute:99"), None);
    }

    #[test]
    fn a_combination_belongs_to_one_action() {
        let mut h = Hotkeys::default();
        h.add(Action::Marker, "Ctrl+Alt+F9".into());
        assert_eq!(h.first(Action::Record), "");
        h.add(Action::Marker, "Mouse 4".into());
        assert_eq!(h.get(Action::Marker).len(), 2);
        h.reset(Action::Record);
        assert_eq!(h.get(Action::Record), ["Ctrl+Alt+F9"]);
        assert_eq!(h.get(Action::Marker), ["Mouse 4"]);
    }

    #[test]
    fn plain_keys_are_watched_and_the_rest_registered() {
        let mut h = Hotkeys(Default::default());
        h.add(Action::SaveReplay, "Comma".into());
        h.add(Action::Talk(1), "Ctrl+Alt+Shift+F23".into());
        h.add(Action::Record, "Ctrl+Alt+Shift+F24".into());
        let (mut registered, mut watched) = (Vec::new(), Vec::new());
        let refused = unsafe { register(&h, HotkeyFocus::Always, &mut registered, &mut watched) };
        assert!(refused.is_empty());
        assert_eq!(registered, [Action::Record]);
        assert_eq!(watched.iter().map(|b| b.action).collect::<Vec<_>>(), [Action::SaveReplay, Action::Talk(1)]);
        unsafe { register(&h, HotkeyFocus::OnlyInKestrel, &mut registered, &mut watched) };
        assert!(registered.is_empty() && watched.len() == 3, "other apps keep the keys");
        unsafe { register(&Hotkeys(Default::default()), HotkeyFocus::Always, &mut registered, &mut watched) };
        assert!(registered.is_empty() && watched.is_empty());
    }

    /// Presses real keys that no keyboard has, so nothing else reacts.
    #[test]
    #[ignore = "sends key presses to the desktop"]
    fn real_key_presses_arrive() {
        let send = |key: u16, up: bool| {
            let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(key), dwFlags: flags, ..Default::default() };
            let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
            assert_eq!(unsafe { SendInput(&[input], size_of::<INPUT>() as i32) }, 1);
            std::thread::sleep(std::time::Duration::from_millis(80));
        };
        let mut h = Hotkeys(Default::default());
        h.add(Action::Record, "F24".into());
        h.add(Action::Talk(1), "F23".into());
        let (tx, rx) = std::sync::mpsc::channel();
        let l = Listener::start(h.clone(), HotkeyFocus::Always, move |a, down| tx.send((a, down)).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(l.refused.lock().is_empty());
        for (key, up) in [(0x87, false), (0x87, true), (0x86, false), (0x86, true)] {
            send(key, up);
        }
        let talk = Action::Talk(1);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [(Action::Record, true), (talk, true), (talk, false)]);
        l.update(&Hotkeys(Default::default()), HotkeyFocus::Always);
        std::thread::sleep(std::time::Duration::from_millis(100));
        send(0x87, false);
        send(0x87, true);
        assert_eq!(rx.try_iter().count(), 0, "removed hotkeys stay quiet");
    }
}
