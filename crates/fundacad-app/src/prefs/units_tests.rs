use super::*;

#[test]
fn a_stored_unit_parses_and_anything_else_is_mm() {
    assert_eq!([Unit::parse(Some("cm")), Unit::parse(Some("in")), Unit::parse(Some("ft")), Unit::parse(None)], [
        Unit::Cm,
        Unit::In,
        Unit::Mm,
        Unit::Mm
    ]);
    assert_eq!(current(), Unit::Mm);
    crate::settings::write(KEY, &"in");
    assert_eq!(current(), Unit::In);
}

#[test]
fn readouts_convert_lengths_areas_and_volumes() {
    assert_eq!(Unit::Mm.spell_length(12.5), "12.5 mm");
    assert_eq!(Unit::Cm.spell_length(12.5), "1.25 cm");
    assert_eq!(Unit::In.spell_length(50.8), "2 in");
    assert_eq!(Unit::Cm.spell_area(250.), "2.5 cm²");
    assert_eq!(Unit::In.spell_volume(25.4 * 25.4 * 25.4 * 3.), "3 in³");
    assert_eq!(Unit::Cm.spell_xyz([10., -25., 0.]), "1, -2.5, 0");
}
