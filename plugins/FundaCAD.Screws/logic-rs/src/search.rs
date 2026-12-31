//! What a typed search finds: sizes such as M4, M4x20 and #10, and words from the names, standards, kinds and drives.

use crate::catalogue::{self as cat, Catalogue};
use crate::words::Words;

pub struct Search {
    /// The words each family answers to, by its place in the catalogue.
    words: Vec<String>,
    sizes: Vec<String>,
}

/// One word of a search, `M4x20` split into its size and its length.
struct Term<'a> {
    text: &'a str,
    size: Option<(&'a str, Option<f64>)>,
}

pub fn drive_label(drive: &str) -> &str {
    match drive {
        "phillips" => "label.phillips",
        "pozidriv" => "label.pozidriv",
        "slot" => "label.slot",
        "hex" => "label.hexSocket",
        "torx" => "label.hexalobularTorx",
        other => other,
    }
}

pub fn category_label(category: &str) -> &str {
    match category {
        "Socket screws" => "label.socketScrews",
        "Machine screws" => "label.machineScrews",
        "Bolts" => "label.bolts",
        "Set screws" => "label.setScrews",
        "Special screws" => "label.specialScrews",
        "Tapping and wood screws" => "label.tappingAndWoodScrews",
        "Nuts" => "label.nuts",
        "Washers" => "label.washers",
        "Inserts" => "label.inserts",
        other => other,
    }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A length as typed, 20 or 12.5 or 1-1/2.
fn length(typed: &str) -> Option<f64> {
    let (whole, part) = match typed.split_once('-') {
        Some((w, p)) => (w.parse().ok()?, p),
        None => (0.0, typed),
    };
    let part = match part.split_once('/') {
        Some((a, b)) => a.parse::<f64>().ok()? / b.parse::<f64>().ok()?,
        None => part.replace(',', ".").parse().ok()?,
    };
    Some(whole + part)
}

impl Search {
    pub fn new(c: &Catalogue, words: &Words) -> Search {
        let of = |f| {
            let standard = cat::standard(f).to_lowercase();
            let mut out = vec![
                cat::name(f).to_lowercase(),
                words.both(&format!("family.{}", cat::family_id(f))),
                words.both(category_label(cat::category(f))),
                standard.replace(' ', ""),
                standard,
            ];
            for d in cat::drives(f).iter().filter(|d| *d != "none") {
                out.push(d.clone());
                out.push(words.both(drive_label(d)));
            }
            out.join(" ")
        };
        let sizes = c.families().iter().flat_map(cat::sizes).map(str::to_lowercase).collect();
        Search { words: c.families().iter().map(of).collect(), sizes }
    }

    fn terms<'a>(&self, typed: &'a str) -> Vec<Term<'a>> {
        let read = |text: &'a str| {
            let known = |s: &str| self.sizes.iter().any(|k| k == s);
            let size = match text.rsplit_once('x') {
                _ if known(text) => Some((text, None)),
                Some((s, l)) if known(s) && !l.is_empty() => length(l).map(|l| (s, Some(l))),
                // M4x is on its way to M4x20.
                Some((s, "")) if known(s) => Some((s, None)),
                _ => None,
            };
            Term { text, size }
        };
        typed.split_whitespace().map(read).collect()
    }

    /// The length a search such as M4x20 names, or the pitch of an M8x1.
    pub fn after_size(&self, typed: &str) -> Option<f64> {
        self.terms(&typed.to_lowercase()).iter().find_map(|t| t.size?.1)
    }

    /// The sizes of the family at `at` that answer to every word of the search, all of them for an empty one.
    pub fn sizes<'a>(&self, c: &'a Catalogue, at: usize, typed: &str) -> Vec<&'a str> {
        let Some(f) = c.families().get(at) else { return Vec::new() };
        let typed = typed.to_lowercase();
        let terms = self.terms(&typed);
        let named = |t: &Term| t.size.is_none() && self.words[at].contains(t.text);
        let left: Vec<&Term> = terms.iter().filter(|t| !named(t)).collect();
        let fits = |size: &&str| {
            let low = size.to_lowercase();
            left.iter().all(|t| match t.size {
                Some((s, None)) => s == low,
                Some((s, Some(l))) => {
                    s == low
                        && (cat::lengths(c, f, size).iter().any(|x| same(*x, l))
                            || cat::pitches(c, f, size).iter().any(|p| same(*p, l)))
                }
                None => low.starts_with(t.text),
            })
        };
        cat::sizes(f).into_iter().filter(fits).collect()
    }
}
