use super::*;

#[test]
fn every_name_finds_one_material_with_figures_that_can_be() {
    let mut seen = std::collections::HashSet::new();
    for m in &MATERIALS {
        for name in [m.name].iter().chain(m.also) {
            assert!(seen.insert(name.to_lowercase()), "{name} is there twice");
            assert_eq!(find(&format!(" {} ", name.to_uppercase())).map(|f| f.name), Some(m.name));
        }
        assert!(!m.made.is_empty() && !m.source.is_empty(), "{}", m.name);
        assert!(m.e > 0.0 && m.nu > 0.0 && m.nu < 0.5 && m.density > 0.8 && m.elongation > 0.0, "{}", m.name);
        assert!(m.strength.is_none_or(|s| s > 0.0 && s < m.e / 10.0), "{}", m.name);
        assert!(m.layers.strength <= 1.0 && m.layers.stiffness <= 1.0, "{}", m.name);
    }
    assert!(find("unobtainium").is_none());
    for made in Made::ALL {
        assert_eq!(Made::of(made.word()), Some(made));
        assert!(made_as(made).count() >= 4);
    }
}

#[test]
fn pla_is_printed_first_and_molded_too() {
    let pla = find("PLA").unwrap();
    assert_eq!(pla.made, [Made::Printed, Made::Molded]);
    assert_eq!(made_as(Made::Molded).next().map(|m| m.name), Some("PLA"));
}
