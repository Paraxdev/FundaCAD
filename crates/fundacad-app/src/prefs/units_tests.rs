use super::*;

#[test]
fn a_stored_unit_parses_and_anything_else_is_mm() {
    assert_eq!(
        [Unit::parse(Some("cm")), Unit::parse(Some("in")), Unit::parse(Some("ft")), Unit::parse(None)],
        [Unit::Cm, Unit::In, Unit::Mm, Unit::Mm]
    );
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

#[test]
fn a_typed_length_reads_in_the_unit_shown_unless_it_names_its_own() {
    assert_eq!(parse_length("12", Unit::Mm), Some(12.));
    assert_eq!(parse_length("2", Unit::Cm), Some(20.));
    assert_eq!(parse_length(" 4 in ", Unit::Mm), Some(101.6));
    assert_eq!(parse_length("4\"", Unit::Mm), Some(101.6));
    assert_eq!(parse_length("3mm", Unit::In), Some(3.));
    assert_eq!(parse_length("1.5 cm", Unit::In), Some(15.));
    assert_eq!(parse_length("0.1 m", Unit::Mm), Some(100.));
    for bad in ["", "abc", "in", "inf", "NaN mm"] {
        assert_eq!(parse_length(bad, Unit::Mm), None, "{bad}");
    }
}

#[test]
fn a_typed_length_takes_a_decimal_comma_and_refuses_a_sign_or_a_guess() {
    assert_eq!(parse_length("1,5", Unit::Mm), Some(1.5));
    assert_eq!(parse_length("2,25 cm", Unit::Mm), Some(22.5));
    assert_eq!(parse_length("-5", Unit::Mm), Some(-5.), "calibrate refuses the sign, the reader keeps it");
    assert_eq!(parse_length("0", Unit::Mm), Some(0.));
    for bad in ["1,000", "1,5,0", "1.5,0", ",5", "5,", "mm", " cm "] {
        assert_eq!(parse_length(bad, Unit::Mm), None, "{bad}");
    }
}
