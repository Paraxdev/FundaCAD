use super::{said, REFUSALS};
use crate::i18n::speak;
use crate::viewport::refusal::plain;

#[test]
fn every_sentence_of_an_enclosure_tool_is_said_by_its_own_line() {
    for (shape, key) in REFUSALS {
        let labels = super::LABELS.iter().filter(|l| !shape.contains(": ") || shape.starts_with(*l));
        for label in labels {
            let mut sentence = if shape.starts_with(label) { shape.to_owned() } else { format!("{label}{shape}") };
            while let Some((head, tail)) = sentence.split_once('{') {
                sentence = format!("{head}7{}", tail.split_once('}').unwrap().1);
            }
            let own = crate::i18n::sentences::said(&[(shape, key)], &sentence).unwrap_or_default();
            assert!(!own.is_empty() && plain(&sentence) == own, "{sentence}");
            assert!(!own.contains(label), "{own} takes the label for a value");
        }
    }
}

#[test]
fn an_enclosure_tool_refuses_in_the_language_of_the_reader() {
    speak("de");
    let wall = "Lip and groove: the wall is 1.5 mm thick, a lip of 1 mm with 0.15 mm clearance needs 2.35 mm";
    assert_eq!(plain(wall), "Die Wand ist 1,5 mm dick, eine Lippe von 1 mm mit 0,15 mm Spiel braucht 2,35 mm");
    let post = "Screw boss: post 2 does not stand on Box with its whole foot, at 3.5, -4";
    assert_eq!(plain(post), "Dom 2 steht nicht mit dem ganzen Fuß auf Box, bei 3,5, -4");
    let bent =
        "Snap hook: closing it bends the arm to 3.1 % strain, more than PLA (1.2 %) should bear again and again. \
                A longer or thinner arm or a smaller catch lowers it.";
    assert!(plain(bent).starts_with("Beim Schließen dehnt sich der Arm um 3,1 %, mehr als PLA"), "{}", plain(bent));
    assert_eq!(said("Groove: the rim is not closed all the way round"), None, "another tool's sentence");
}
