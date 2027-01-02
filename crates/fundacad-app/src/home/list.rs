//! Home's cards as data: the recent files or a folder's documents, filtered by the search and sorted.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::files::recent::Recent;

pub const SORT_KEY: &str = "home.sort";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    pub opened_at: Option<u64>,
    pub edited_at: Option<u64>,
    pub missing: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Opened,
    Edited,
    Name,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Opened, Sort::Edited, Sort::Name];

    pub fn id(self) -> &'static str {
        match self {
            Sort::Opened => "opened",
            Sort::Edited => "edited",
            Sort::Name => "name",
        }
    }

    pub fn parse(s: Option<&str>) -> Sort {
        Sort::ALL.into_iter().find(|m| Some(m.id()) == s).unwrap_or_default()
    }

    /// A folder has no open order of its own, so it sorts by edit time instead.
    pub fn in_folder(self) -> Sort {
        if self == Sort::Opened {
            Sort::Edited
        } else {
            self
        }
    }
}

/// The file's name without its extension.
pub fn display_name(path: &Path) -> String {
    path.file_stem().map_or_else(|| path.display().to_string(), |s| s.to_string_lossy().into())
}

fn is_uuid(name: &str) -> bool {
    let groups = name.split('-').map(str::len);
    groups.eq([8, 4, 4, 4, 12]) && name.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

/// The last two folder names above the file, as "work/brackets".
pub fn folder_label(path: &Path) -> String {
    let names: Vec<String> = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    // iOS keeps the app's files in a folder named by a UUID, which says nothing to anyone.
    let own = names.iter().rposition(|n| is_uuid(n)).map_or(0, |i| i + 1);
    let own = if own == names.len() { 0 } else { own };
    names[names.len().saturating_sub(2).max(own)..].join("/")
}

pub fn mtime_ms(meta: &std::fs::Metadata) -> Option<u64> {
    meta.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as u64)
}

/// Each recent file with its edit time, `stat` reads the disk so tests can stand in for it.
pub fn recent_entries(recents: &[Recent], stat: impl Fn(&Path) -> Option<u64>) -> Vec<Entry> {
    recents
        .iter()
        .map(|r| {
            let edited = stat(&r.path);
            Entry {
                path: r.path.clone(),
                name: display_name(&r.path),
                folder: folder_label(&r.path),
                opened_at: Some(r.opened_at),
                edited_at: edited,
                missing: edited.is_none(),
            }
        })
        .collect()
}

/// Lower case with the accents of Latin letters taken off, so "Equerre" finds "Équerre".
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'ď' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ř' => 'r',
            'ś' | 'š' => 's',
            'ť' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            c => c,
        })
        .collect()
}

/// Every word of the query is somewhere in the text, case and accents ignored.
pub fn matches_query(text: &str, query: &str) -> bool {
    let hay = fold(text);
    fold(query).split_whitespace().all(|w| hay.contains(w))
}

pub fn filter(entries: Vec<Entry>, query: &str) -> Vec<Entry> {
    entries.into_iter().filter(|e| matches_query(&format!("{} {}", e.name, e.folder), query)).collect()
}

pub fn sort(mut entries: Vec<Entry>, mode: Sort) -> Vec<Entry> {
    let time = |e: &Entry| match mode {
        Sort::Opened => e.opened_at,
        _ => e.edited_at.or(e.opened_at),
    };
    entries.sort_by(|a, b| {
        let by_time = if mode == Sort::Name { std::cmp::Ordering::Equal } else { time(b).cmp(&time(a)) };
        by_time.then_with(|| fold(&a.name).cmp(&fold(&b.name)))
    });
    entries
}
