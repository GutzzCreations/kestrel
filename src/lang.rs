//! Languages. The code holds the English texts, and a table per language is unpacked only when
//! that language is chosen. A text without a translation stays English.

use crate::model::Language;
use parking_lot::RwLock;
use std::{borrow::Cow, collections::HashMap, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

const ENGLISH: &str = include_str!("../lang/en.txt");

/// The languages the app speaks, by their own names.
pub const ALL: &[(Language, &str)] = &[(Language::English, "English"), (Language::Spanish, "Español")];

fn table(l: Language) -> Option<(&'static str, &'static str)> {
    match l {
        Language::Spanish => Some(("es", include_str!("../lang/es.txt"))),
        _ => None,
    }
}

struct Table {
    language: Language,
    exact: HashMap<Cow<'static, str>, Cow<'static, str>>,
    /// Texts with changing parts, as the fixed pieces around those.
    patterns: Vec<(Vec<Cow<'static, str>>, Vec<Cow<'static, str>>)>,
}

static ON: AtomicBool = AtomicBool::new(false);
static TABLE: RwLock<Option<Table>> = RwLock::new(None);

fn unescape(s: &'static str) -> Cow<'static, str> {
    if s.contains('\\') { s.replace("\\n", "\n").replace("\\\"", "\"").into() } else { s.into() }
}

/// Splits a text at its `{...}` parts.
fn pieces(s: &str) -> Vec<Cow<'static, str>> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some((before, after)) = rest.split_once('{') {
        out.push(before.to_string().into());
        rest = after.split_once('}').map_or("", |x| x.1);
    }
    out.push(rest.to_string().into());
    out
}

impl Table {
    fn new(language: Language, text: &'static str) -> Self {
        let mut t = Self { language, exact: HashMap::new(), patterns: Vec::new() };
        for (english, other) in ENGLISH.lines().zip(text.lines()).filter(|p| !p.1.is_empty()) {
            let (english, other) = (unescape(english), unescape(other));
            if english.contains('{') {
                t.patterns.push((pieces(&english), pieces(&other)));
            } else {
                t.exact.insert(english, other);
            }
        }
        // The more fixed text, the surer the match.
        t.patterns.sort_by_key(|p| std::cmp::Reverse(p.0.iter().map(|s| s.len()).sum::<usize>()));
        t
    }

    fn find(&self, text: &str) -> Option<String> {
        if let Some(t) = self.exact.get(text) {
            return Some(t.to_string());
        }
        self.patterns.iter().find_map(|(from, to)| {
            let mut rest = text.strip_prefix(&*from[0])?;
            let mut parts = Vec::new();
            for (i, piece) in from[1..].iter().enumerate() {
                let last = i + 2 == from.len();
                let at = if last { rest.ends_with(&**piece).then(|| rest.len() - piece.len())? } else { rest.find(&**piece)? };
                parts.push(&rest[..at]);
                rest = &rest[at + piece.len()..];
            }
            let mut out = to[0].to_string();
            for (part, piece) in parts.iter().zip(&to[1..]) {
                // Reasons and states inside a text have a translation of their own.
                out.push_str(&self.find(part).unwrap_or_else(|| part.to_string()));
                out.push_str(piece);
            }
            Some(out)
        })
    }
}

/// Switches languages. Costs nothing if it is the current one.
pub fn choose(wanted: Language) {
    let l = if wanted == Language::System { system() } else { wanted };
    if TABLE.read().as_ref().map_or(Language::English, |t| t.language) != l {
        *TABLE.write() = table(l).map(|(_, text)| Table::new(l, text));
        ON.store(l != Language::English, Relaxed);
    }
}

/// The language of Windows, if the app speaks it.
fn system() -> Language {
    let mut name = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut name) }.max(1) as usize;
    let name = String::from_utf16_lossy(&name[..n - 1]);
    let speaks = |l: &Language| table(*l).is_some_and(|t| name.starts_with(t.0));
    ALL.iter().map(|l| l.0).find(speaks).unwrap_or(Language::English)
}

/// What had no translation, for the tests.
#[cfg(test)]
pub static MISSED: parking_lot::Mutex<std::collections::BTreeSet<String>> = parking_lot::Mutex::new(std::collections::BTreeSet::new());

/// The text in the chosen language.
pub fn t(text: &str) -> Cow<'_, str> {
    if !ON.load(Relaxed) {
        return text.into();
    }
    let found = TABLE.read().as_ref().and_then(|t| t.find(text));
    #[cfg(test)]
    if found.is_none() {
        MISSED.lock().insert(text.into());
    }
    found.map_or(text.into(), Cow::Owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_complete_and_lines_up() {
        let english: Vec<_> = ENGLISH.lines().collect();
        for (l, name) in ALL {
            let Some((_, text)) = table(*l) else { continue };
            let lines: Vec<_> = text.lines().collect();
            assert_eq!(lines.len(), english.len(), "{name}");
            for (e, o) in english.iter().zip(&lines) {
                assert!(!o.is_empty(), "{name} lacks: {e}");
                assert_eq!(pieces(e).len(), pieces(o).len(), "{name}: {e} / {o}");
                // Catches a table that slipped by a line.
                let end = |s: &str| s.chars().last().filter(|c| ".?:".contains(*c));
                assert_eq!(end(e), end(o), "{name}: {e} / {o}");
                assert_eq!(e.matches("\\n").count(), o.matches("\\n").count(), "{name}: {e}");
            }
        }
    }

    #[test]
    fn changing_parts_stay_and_reasons_are_translated() {
        let t = Table::new(Language::Spanish, table(Language::Spanish).unwrap().1);
        let find = |s| t.find(s);
        assert_eq!(find("Settings").as_deref(), Some("Ajustes"));
        assert_eq!(find("Studio mode is on").as_deref(), Some("Modo estudio: activado"));
        assert_eq!(find("Screenshot saved: a {b}.png").as_deref(), Some("Captura guardada: a {b}.png"));
        assert_eq!(
            find("Not live. The server does not answer.").as_deref(),
            Some("No estás en directo. El servidor no responde.")
        );
        assert_eq!(find("Something nobody translated"), None);
    }
}
