use gpui::{px, size, Bounds, Pixels, VisualTestContext};
use serde_json::json;

use super::Prefs;
use crate::inspect::{bedfit, filament, overhang};
use crate::shell::test_app;
use crate::viewport::inspecting::Card;

const LANGS: [&str; 6] = ["en", "de", "es", "fr", "ja", "zh-CN"];
/// Window widths that give a card of 300, 240 and 180 px, the last beside the render panel and Items.
const WINDOWS: [(f32, f32); 3] = [(1440., 300.), (1080., 240.), (1000., 180.)];

fn redraw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn run(command: &'static str, cx: &mut VisualTestContext) {
    redraw(cx);
    cx.update(|window, cx| crate::commands::run(command, window, cx));
}

fn holds(a: &Bounds<Pixels>, b: &Bounds<Pixels>) -> bool {
    b.left() >= a.left() - px(0.5) && b.right() <= a.right() + px(0.5)
}

fn buttons(card: Card) -> Vec<String> {
    let steps = |ids: &[&str]| ids.iter().flat_map(|i| [format!("{i}:down"), format!("{i}:up")]).collect::<Vec<_>>();
    let mut all = vec!["inspect:close".to_string()];
    match card {
        Card::Measure => all.extend(["measure:pin".into(), "measure:clear".into()]),
        Card::Properties => {
            all.extend(filament::MATERIALS.iter().map(|m| format!("material:{}", m.id)));
            all.push(format!("material:{}", filament::CUSTOM));
            all.extend(steps(&["density", "infill", "wall"]));
        }
        Card::Overhang => {
            all.extend(overhang::DIRECTIONS.iter().map(|d| format!("up:{d}")));
            all.extend(steps(&["threshold"]));
        }
        Card::Draft => {
            all.extend(overhang::DIRECTIONS.iter().map(|d| format!("pull:{d}")));
            all.push("pull:face".into());
            all.extend(steps(&["least"]));
        }
        Card::Interference => {
            all.extend(["clearance".into(), "interference:check".into()]);
            all.extend(steps(&["gap"]));
        }
        Card::Printability => {
            all.push("print:check".into());
            all.extend(steps(&["nozzle", "layer", "overhang", "mingap", "bridge"]));
        }
        Card::BedFit => {
            all.extend(bedfit::PRESETS.iter().map(|b| format!("bed:{}", b.id)));
            all.push("bed:custom".into());
            all.extend(steps(&["bed0", "bed1", "bed2"]));
        }
        Card::Explode => all.extend(
            ["way:center", "way:x", "way:y", "way:z", "parts:all", "parts:selected", "explode-distance", "explode:off"]
                .map(String::from),
        ),
    }
    all
}

#[test]
fn every_button_of_an_inspect_card_stays_inside_it_in_any_language() {
    let mut app = test_app::with_real_letters();
    let Some((_, vp, cx)) = test_app::open(&mut app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 31.0, "width": 17.0, "height": 9.0}]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    test_app::wait("the box", cx, |cx| vp.read(cx).shows_model());
    cx.update(|_, cx| {
        let p = cx.global_mut::<Prefs>();
        p.clearance = Some(0.2);
        p.filament.material = filament::CUSTOM.into();
        p.bed = "custom";
    });
    let mut bad = vec![];
    for card in [
        Card::Measure,
        Card::Properties,
        Card::Overhang,
        Card::Draft,
        Card::Interference,
        Card::Printability,
        Card::BedFit,
        Card::Explode,
    ] {
        cx.update(|_, cx| {
            vp.update(cx, |v, cx| match card {
                Card::Measure => v.demo_probes("gap", cx),
                Card::Explode => {
                    v.explode(cx);
                    v.open_card(Some(card), cx)
                }
                _ => v.open_card(Some(card), cx),
            })
        });
        for (window, wide) in WINDOWS {
            let tight = wide == 180.;
            cx.simulate_resize(size(px(window), px(1400.)));
            run(if tight { "workspace-render" } else { "workspace-model" }, cx);
            if tight {
                run("toggle-items", cx);
            }
            for lang in LANGS {
                crate::i18n::speak(lang);
                redraw(cx);
                let id = match card {
                    Card::Measure => "inspect-measure",
                    Card::Properties => "inspect-properties",
                    Card::Overhang => "inspect-overhang",
                    Card::Draft => "inspect-draft",
                    Card::Interference => "inspect-interference",
                    Card::Printability => "inspect-print",
                    Card::BedFit => "inspect-bed",
                    Card::Explode => "inspect-explode",
                };
                let frame = cx.debug_bounds(id).expect(id);
                assert_eq!(frame.size.width, px(wide), "{card:?} at {window}");
                if card == Card::Measure && wide == 180. && (lang == "de" || lang == "fr") {
                    let pin = cx.debug_bounds("measure:pin").unwrap();
                    assert!(pin.size.height > px(26.), "{lang}: the words take a second line, {pin:?}");
                }
                for name in buttons(card) {
                    let b = cx.debug_bounds(name.clone().leak()).unwrap_or_else(|| panic!("{card:?} {name} not drawn"));
                    if !holds(&frame, &b) {
                        let over = (frame.left() - b.left()).max(b.right() - frame.right());
                        bad.push(format!("{card:?} {wide} {lang} {name} by {over:?}"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
