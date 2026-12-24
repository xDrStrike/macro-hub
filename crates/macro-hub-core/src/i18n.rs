//! Texte der Oberfläche: Jede Sprache ist eine Datei in `locales/`, der Code kennt nur Schlüssel.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        LazyLock,
    },
};

type Catalog = BTreeMap<String, String>;

/// (Kürzel, Inhalt) je Datei in `locales/`, erzeugt von `build.rs`.
const LOCALES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// Ersatz für fehlende Texte und Sprache, solange keine gewählt ist.
const FALLBACK: &str = "en-US";

struct Locale {
    code: &'static str,
    texts: Catalog,
}

/// Die mitgelieferten Sprachen stehen vorn, weitere folgen nach ihrem Namen.
const FIRST: [&str; 3] = [FALLBACK, "en-GB", "de"];

static CATALOGS: LazyLock<Vec<Locale>> = LazyLock::new(|| {
    let mut all: Vec<Locale> = LOCALES
        .iter()
        .map(|&(code, text)| Locale {
            code,
            texts: toml::from_str(text).unwrap_or_else(|e| panic!("locales/{code}.toml: {e}")),
        })
        .collect();
    all.sort_by_key(|l| {
        let first = FIRST.iter().position(|c| *c == l.code);
        (first.unwrap_or(FIRST.len()), l.texts.get("language.name").cloned())
    });
    all
});

/// Eine Sprache, zu der es eine Datei gibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language(usize);

impl Language {
    pub fn all() -> impl Iterator<Item = Language> {
        (0..CATALOGS.len()).map(Language)
    }

    /// Kürzel wie der Dateiname, z. B. `en-GB`.
    pub fn from_code(code: &str) -> Option<Language> {
        CATALOGS.iter().position(|l| l.code == code).map(Language)
    }

    pub fn code(self) -> &'static str {
        CATALOGS[self.0].code
    }

    /// Name der Sprache in ihr selbst, aus ihrer Datei.
    pub fn name(self) -> &'static str {
        CATALOGS[self.0]
            .texts
            .get("language.name")
            .map_or(self.code(), String::as_str)
    }
}

impl Default for Language {
    fn default() -> Self {
        Language::from_code(FALLBACK).expect("locales/en-US.toml fehlt")
    }
}

impl Serialize for Language {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

/// Eine Sprache, deren Datei es nicht (mehr) gibt, wird zum Standard.
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Ok(Language::from_code(&code).unwrap_or_default())
    }
}

/// Index in `CATALOGS`; `usize::MAX` heißt: noch nichts gewählt.
static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);

pub fn set_language(language: Language) {
    CURRENT.store(language.0, Ordering::Relaxed);
}

fn current() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        usize::MAX => Language::default(),
        index => Language(index),
    }
}

/// Text in `language`, ersatzweise aus en-US.
pub fn lookup(language: Language, key: &str) -> Option<&'static str> {
    let catalogs: &'static [Locale] = &CATALOGS;
    catalogs[language.0]
        .texts
        .get(key)
        .or_else(|| catalogs[Language::default().0].texts.get(key))
        .map(String::as_str)
}

/// Text zum Schlüssel in der gewählten Sprache; unbekannte Schlüssel erscheinen selbst.
pub fn t(key: &'static str) -> &'static str {
    lookup(current(), key).unwrap_or(key)
}

/// Wie `t`, mit Werten für Platzhalter wie `{name}`.
pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    fill(t(key), args)
}

/// Ersetzt in einem Durchgang, damit Werte mit Klammern nicht erneut ersetzt werden.
fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let hit = args.iter().find_map(|(name, value)| {
            let tail = rest[1..].strip_prefix(name)?.strip_prefix('}')?;
            Some((*value, tail))
        });
        match hit {
            Some((value, tail)) => {
                out.push_str(value);
                rest = tail;
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path};

    fn placeholders(s: &str) -> BTreeSet<&str> {
        s.split('{')
            .skip(1)
            .filter_map(|p| p.split_once('}').map(|x| x.0))
            .collect()
    }

    fn texts(code: &str) -> &'static Catalog {
        &CATALOGS[Language::from_code(code).unwrap().0].texts
    }

    /// Englische Varianten dürfen lückenhaft sein, alle anderen Sprachen sind vollständig.
    #[test]
    fn catalogs_match() {
        let us = texts("en-US");
        for Locale { code, texts } in CATALOGS.iter() {
            assert!(texts.contains_key("language.name"), "{code}: language.name fehlt");
            for (key, text) in texts {
                let english = us.get(key).unwrap_or_else(|| panic!("{code}: {key} fehlt in en-US"));
                assert_eq!(placeholders(text), placeholders(english), "{code}: {key}");
            }
            if !code.starts_with("en-") {
                let missing: Vec<_> = us.keys().filter(|k| !texts.contains_key(*k)).collect();
                assert!(missing.is_empty(), "{code}: {missing:?} fehlen");
            }
        }
    }

    #[test]
    fn lookup_and_fill() {
        let language = |code| Language::from_code(code).unwrap();
        assert_eq!(lookup(language("de"), "common.save"), Some("Speichern"));
        assert_eq!(lookup(language("en-GB"), "common.save"), Some("Save"));
        assert_eq!(lookup(language("en-GB"), "appearance.accent"), Some("Accent colour"));
        assert_eq!(fill("{a} and {b} {c}", &[("a", "{b}"), ("b", "2")]), "{b} and 2 {c}");
    }

    #[test]
    fn unknown_language_falls_back() {
        #[derive(Deserialize)]
        struct Ui {
            language: Language,
        }
        let ui: Ui = toml::from_str("language = \"xx\"").unwrap();
        assert_eq!(ui.language.code(), "en-US");
    }

    fn sources(dir: &Path, out: &mut String) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs") {
                out.push_str(&fs::read_to_string(path).unwrap());
            }
        }
    }

    /// Jeder benutzte Schlüssel existiert, und jeder vorhandene wird benutzt.
    #[test]
    fn keys_and_code_agree() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut code = String::new();
        for name in ["macro-hub", "macro-hub-core", "macro-hubd"] {
            sources(&crates.join(name).join("src"), &mut code);
        }
        for call in ["t(", "tf("] {
            for (at, _) in code.match_indices(call) {
                let before = code[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                if let Some(literal) = code[at + call.len()..].trim_start().strip_prefix('"') {
                    let key = literal.split('"').next().unwrap();
                    assert!(texts("en-US").contains_key(key), "unbekannter Schlüssel {key}");
                }
            }
        }
        // `language.name` liest `Language::name`, also nur diese Datei.
        for key in texts("en-US").keys().filter(|k| *k != "language.name") {
            assert!(code.contains(&format!("\"{key}\"")), "unbenutzter Schlüssel {key}");
        }
    }
}
