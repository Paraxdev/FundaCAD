use super::refusal;
use crate::i18n::speak;

const GERMAN: [(&str, &str); 9] = [
    (
        "the fixed face got no elements, it is probably narrower than the element size, use a smaller element size or fix a larger face, the thinnest wall is about 0.45 mm thick, near (1.5, 0.0, 12.0) mm",
        "Die feste Fläche ist zu schmal für das Netz, dünnste Wand 0,45 mm bei (1,5; 0,0; 12,0) mm, wählen Sie eine breitere Fläche.",
    ),
    (
        "the load is only on fixed faces, a fixed face does not move, so the load pushes on the fixture and not the part, load a face that is not fixed",
        "Die Last liegt nur auf festen Flächen und bewegt das Teil nicht. Belasten Sie eine freie Fläche.",
    ),
    (
        "the body can still slide along Z, add a support that holds it that way",
        "Der Körper kann noch entlang Z rutschen. Fügen Sie eine Halterung hinzu, die ihn in dieser Richtung hält.",
    ),
    (
        "the body can still turn about the hole's axis through (2.5, 0, 0), a slider leaves a hole free to turn, add another support",
        "Der Körper kann sich noch um die Bohrung bei (2,5; 0; 0) drehen. Fügen Sie eine weitere Halterung hinzu.",
    ),
    (
        "the body can still turn about an axis along (0.6, 0.8, 0) through (1, 2, 3), add a support that holds it that way",
        "Der Körper kann sich noch um eine Achse entlang (0,6; 0,8; 0) durch (1; 2; 3) drehen. Fügen Sie eine weitere Halterung hinzu.",
    ),
    (
        "support 2 (supports[1].faces[0]) matches no face of body3",
        "Eine Fläche von Halterung 2 fehlt im aktuellen Modell. Legen Sie die Flächen neu fest.",
    ),
    (
        "spot 1 of load 3 (loads[2]) is not on body1, the body's surface is 4.000 mm from (1, 2, 3) and its radius is 2.000 mm, place it on the body again",
        "Stelle 1 von Last 3 liegt nicht auf dem Körper. Setzen Sie sie neu.",
    ),
    (
        "body1 is 3 separate solids, the analysis takes one solid, split it into bodies or join the pieces",
        "Dieser Körper besteht aus 3 getrennten Teilen, untersucht wird immer nur eines. Trennen Sie ihn in Körper, oder verbinden Sie die Teile.",
    ),
    (
        "there is not enough memory to solve this mesh, use a larger element size, note that a feature failed, the first (f3): Shell: thickness must not be 0",
        "",
    ),
];

#[test]
fn a_refused_study_speaks_the_language_of_the_app() {
    speak("de");
    for (english, german) in GERMAN {
        let said = refusal(english, false);
        if german.is_empty() {
            assert!(said.starts_with("Zu wenig Arbeitsspeicher") || said.contains("Speicher"), "{said}");
            assert!(said.contains("Außerdem ist ein Schritt fehlgeschlagen"), "{said}");
            assert!(!said.contains("thickness"), "{said}");
        } else {
            assert_eq!(said, german);
        }
    }
}

#[test]
fn a_refusal_nothing_knows_still_names_the_rows_as_the_panel_does() {
    assert_eq!(refusal("load 2 (loads[1]) is new to the panel", false), "Load 2 is new to the panel.");
}
