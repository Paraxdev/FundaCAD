use super::{in_full, Unit};

#[test]
fn a_unit_after_a_number_is_a_word() {
    for (text, shown, want) in [
        ("25 mm", Unit::Mm, "25 millimeters"),
        ("1 mm, 1.5 cm", Unit::Mm, "1 millimeter, 1.5 centimeters"),
        ("-3mm", Unit::Mm, "-3 millimeters"),
        ("Area 12.5 mm². Volume 8 mm³.", Unit::Mm, "Area 12.5 square millimeters. Volume 8 cubic millimeters."),
        ("1.57 in wide", Unit::In, "1.57 inches wide"),
        ("2 in x 3 in, saved 3 in Parts", Unit::In, "2 inches x 3 inches, saved 3 in Parts"),
    ] {
        assert_eq!(in_full(text, shown), want);
    }
}

#[test]
fn what_is_no_measure_stays() {
    for text in ["Saved 3 in Parts", "M6 mm-wave", "2 mmap", "300 mm/s", "Sketch 12", "mm", "", "Ø 4,", "45°"] {
        let want = text.to_owned();
        assert_eq!(in_full(text, Unit::Mm), want);
    }
}
