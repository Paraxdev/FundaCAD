//! The package's own locales inside the logic: what the search matches a name against, and the labels it fills itself
//! since a choice's options take no values.

use std::collections::BTreeMap;

const LOCALES: [(&str, &str); 6] = [
    ("en", include_str!("../../locales/en.json")),
    ("de", include_str!("../../locales/de.json")),
    ("es", include_str!("../../locales/es.json")),
    ("fr", include_str!("../../locales/fr.json")),
    ("ja", include_str!("../../locales/ja.json")),
    ("zh-CN", include_str!("../../locales/zh-CN.json")),
];

type Map = BTreeMap<String, String>;

pub struct Words {
    en: Map,
    here: Map,
}

fn read(locale: &str) -> Map {
    let json = LOCALES.iter().find(|(k, _)| *k == locale).map_or("{}", |(_, j)| j);
    serde_json::from_str(json).unwrap_or_default()
}

impl Words {
    pub fn new(locale: &str) -> Words {
        Words { en: read("en"), here: if locale == "en" { Map::new() } else { read(locale) } }
    }

    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.here.get(key).or_else(|| self.en.get(key)).map_or(key, String::as_str)
    }

    pub fn fill(&self, key: &str, name: &str, value: &str) -> String {
        self.t(key).replace(&format!("{{{name}}}"), value)
    }

    /// `key` in English and in the person's language, lowercase.
    pub fn both(&self, key: &str) -> String {
        let of = |m: &Map| m.get(key).map(|s| s.to_lowercase()).unwrap_or_default();
        format!("{} {}", of(&self.en), of(&self.here))
    }
}
