use super::*;
use crate::theme::custom;
use crate::theme::palette::{NOIR, SHIPPED};

#[test]
fn every_shipped_palette_passes_every_pair() {
    for sh in SHIPPED {
        assert_eq!(of(&sh.palette), [], "{}", sh.id);
    }
}

#[test]
fn the_worst_pairs_are_named_by_the_files_own_tokens() {
    let file = r##"{"--text-mute": "#4a4458", "--accent": "#33313f", "--on-accent": "#ffffff"}"##;
    let (c, _) = custom::parse(file, "dusk.json", &[]).expect("a theme");
    let short = of(&c.palette);
    let mute = short.iter().find(|s| (s.fg, s.on) == ("--text-mute", "--panel")).expect("the muted text fails");
    assert_eq!(mute.min, 4.5);
    assert!((mute.ratio - c.palette.text_mute.contrast(NOIR.panel)).abs() < 0.01);
    assert!(short.is_sorted_by(|a, b| a.ratio / a.min <= b.ratio / b.min));
    assert_eq!(short.iter().filter(|s| s.fg == "--on-accent").count(), 0);
    let said = describe(&short).expect("a sentence");
    let worst = &short[0];
    assert!(said.starts_with(&format!("{} color pairs", short.len())), "{said}");
    assert!(said.contains(&format!("{} on {} is {}:1, needs {}:1", worst.fg, worst.on, worst.ratio, worst.min)));
    assert!(said.ends_with(&format!("and {} more.", short.len() - 3)), "{said}");
    assert_eq!(describe(&[]), None);
}
