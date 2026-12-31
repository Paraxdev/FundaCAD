use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{
    action, choice, frame, line, remembered, rows, stepper, striped_swatch, swatch, toast, wrapping_action, Prefs,
};
use crate::i18n::{self, tr};
use crate::inspect::explode::Way;
use crate::inspect::{bedfit, clash, draft, filament, measure, overhang, printcheck, props, spell};
use crate::selection::Pick;
use crate::shell::render_dock::{knob_moves, slider, slider_frac, slider_value};
use crate::shell::Shell;
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::ui::text;
use crate::viewport::explode::Explode;
use crate::viewport::inspecting::{Asked, Card, Shade};
use crate::viewport::Viewport;

fn selected_bodies(v: &Viewport) -> Vec<String> {
    crate::inspect::isolate::unique(v.selection().picks.iter().filter_map(|p| p.body().map(str::to_string)))
}

fn prefs(cx: &mut App, f: impl FnOnce(&mut Prefs)) {
    cx.update_global::<Prefs, _>(|p, _| {
        f(p);
        remembered::write(p);
    });
    cx.refresh_windows();
}

pub(super) fn check_interference(viewport: &Entity<Viewport>, cx: &mut App) {
    let clearance = cx.global::<Prefs>().clearance;
    let mut fields = serde_json::Map::new();
    if let Some(gap) = clearance {
        fields.insert("clearance".into(), gap.into());
    }
    viewport.update(cx, |v, cx| v.ask(Card::Interference, "interference", fields, cx));
}

fn check_print(viewport: &Entity<Viewport>, cx: &mut App) {
    let fields = cx.global::<Prefs>().check.fields(&selected_bodies(viewport.read(cx)));
    viewport.update(cx, |v, cx| v.ask(Card::Printability, "printability", fields, cx));
}

/// What an engine check said so far, Busy and Failed as a line.
fn asked<'a>(v: &'a Viewport, card: Card) -> Result<Option<&'a serde_json::Map<String, serde_json::Value>>, String> {
    match v.inspecting().asked.as_ref().filter(|(c, _)| *c == card).map(|(_, a)| a) {
        None => Ok(None),
        Some(Asked::Busy) => Err(i18n::t("inspect.checking")),
        Some(Asked::Failed(why)) => Err(tr!("inspect.checkFailed", why = why.as_str())),
        Some(Asked::Done(m)) => Ok(Some(m)),
    }
}

impl Shell {
    pub(super) fn card(&self, t: &Theme, card: Card, cx: &mut Context<Self>) -> Stateful<Div> {
        match card {
            Card::Measure => self.measure_card(t, cx),
            Card::Properties => self.properties_card(t, cx),
            Card::Overhang => self.overhang_card(t, cx),
            Card::Draft => self.draft_card(t, cx),
            Card::Interference => self.interference_card(t, cx),
            Card::Printability => self.printability_card(t, cx),
            Card::BedFit => self.bed_card(t, cx),
            Card::Explode => self.explode_card(t, cx),
        }
    }

    fn measure_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let probes = &v.inspecting().probes;
        let shown = measure::rows(probes.first(), probes.get(1));
        let any = !probes.is_empty();
        let pin = v.measure_pin();
        let why = pin.as_ref().and_then(|p| p.as_ref().err().cloned());
        let can_pin = matches!(pin, Some(Ok(_)));
        frame(t, &i18n::t("tool.measure"), "inspect-measure", cx)
            .child(self.measured(t, &shown, cx))
            .when_some(why, |d, why| d.child(text(t, FS_SMALL).text_color(t.text_mute).child(why)))
            .when(any, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(S_2))
                        .when(can_pin, |d| {
                            let pin = wrapping_action(t, "measure:pin", "plus", i18n::t("inspect.pin.button"));
                            d.child(pin.on_click(
                                cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.pin_measure(cx))),
                            ))
                        })
                        .child(action(t, "measure:clear", "minus", i18n::t("tool.target.clear"), false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.viewport.update(cx, |v, cx| {
                                    v.open_card(None, cx);
                                    v.open_card(Some(Card::Measure), cx);
                                })
                            }),
                        )),
                )
            })
    }

    fn properties_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.viewport.read(cx).properties();
        let solid = p.faults.is_empty();
        let f = cx.global::<Prefs>().filament.clone();
        let mut card = frame(t, &props::title(&p.picked), "inspect-properties", cx);
        let Some(found) = p.found else {
            return card.child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("inspect.nothingToMeasure")));
        };
        card = card.child(rows(t, &props::rows(&found, solid)));
        card = card.children(p.faults.into_iter().map(|f| text(t, FS_SMALL).text_color(t.text_mute).child(f)));
        if !solid {
            return card;
        }
        let mut materials = div().flex().flex_wrap().gap(px(S_1));
        for m in filament::MATERIALS
            .iter()
            .map(|m| (m.id, m.label.to_string()))
            .chain([(filament::CUSTOM, i18n::t("field.option.custom"))])
        {
            let id = m.0;
            materials = materials.child(
                choice(t, format!("material:{id}"), m.1, f.material == id)
                    .on_click(move |_, _, cx| prefs(cx, |p| p.filament.material = id.to_string())),
            );
        }
        card.child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(i18n::t("inspect.printEstimate")))
            .child(materials)
            .when(f.material == filament::CUSTOM, |d| {
                d.child(stepper(
                    t,
                    "density",
                    i18n::t("properties.density"),
                    format!("{} g/cm³", spell(f.custom_density)),
                    |dir, cx| {
                        prefs(cx, |p| {
                            let next = p.filament.custom_density + 0.01 * dir;
                            p.filament.custom_density = next.clamp(0.01, remembered::MAX_DENSITY)
                        })
                    },
                ))
            })
            .child(stepper(
                t,
                "infill",
                i18n::t("properties.infill"),
                format!("{} %", spell(f.infill_pct)),
                |dir, cx| prefs(cx, |p| p.filament.infill_pct = (p.filament.infill_pct + 5.0 * dir).clamp(0.0, 100.0)),
            ))
            .child(stepper(
                t,
                "wall",
                i18n::t("properties.wallThickness"),
                format!("{} mm", spell(f.wall_mm)),
                |dir, cx| {
                    prefs(cx, |p| {
                        p.filament.wall_mm = (p.filament.wall_mm + 0.4 * dir).clamp(0.0, remembered::MAX_WALL)
                    })
                },
            ))
            .child(rows(t, &filament::rows(found.volume, found.area, &f)))
    }

    fn overhang_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let shade = v.inspecting().shade;
        let areas = v.overhang_areas();
        let mut ups = div().flex().flex_wrap().gap(px(S_1));
        for (i, name) in overhang::DIRECTIONS.into_iter().enumerate() {
            ups = ups.child(choice(t, format!("up:{name}"), name, shade.up == i).on_click(cx.listener(
                move |this, _, _, cx| this.viewport.update(cx, |v, cx| v.set_shade(Shade { up: i, ..shade }, cx)),
            )));
        }
        let vp = self.viewport.clone();
        let tints = [overhang::Tint::Overhang, overhang::Tint::Wall, overhang::Tint::Top];
        frame(t, &i18n::t("tool.overhang"), "inspect-overhang", cx)
            .child(line(t, i18n::t("overhang.buildDirection"), ""))
            .child(ups)
            .child(stepper(
                t,
                "threshold",
                i18n::t("overhang.threshold"),
                format!("{}°", spell(shade.threshold as f64)),
                move |dir, cx| {
                    vp.update(cx, |v, cx| {
                        let threshold = (shade.threshold + 5.0 * dir as f32).clamp(0.0, 90.0);
                        v.set_shade(Shade { threshold, ..shade }, cx)
                    })
                },
            ))
            .children(overhang::rows(areas).into_iter().zip(tints).map(|((k, val), tint)| {
                div().flex().items_center().gap(px(S_2)).child(swatch(tint.rgb())).child(line(t, k, val).flex_1())
            }))
            .child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("inspect.overhang.hint")))
    }

    fn draft_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let check = v.inspecting().draft;
        let (aiming, areas) = (v.draft_aiming(), v.draft_areas());
        let mut pulls = div().flex().flex_wrap().gap(px(S_1));
        for (i, name) in overhang::DIRECTIONS.into_iter().enumerate() {
            let on = !aiming && check.pull == draft::Pull::Axis(i);
            pulls = pulls.child(choice(t, format!("pull:{name}"), name, on).on_click(cx.listener(
                move |this, _, _, cx| {
                    let pull = draft::Pull::Axis(i);
                    this.viewport.update(cx, |v, cx| v.set_draft(draft::Check { pull, ..check }, cx))
                },
            )));
        }
        let on_face = aiming || matches!(check.pull, draft::Pull::Face(_));
        pulls = pulls.child(
            choice(t, "pull:face", i18n::t("tool.target.face"), on_face)
                .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.aim_draft(cx)))),
        );
        let vp = self.viewport.clone();
        frame(t, &i18n::t("tool.draftCheck"), "inspect-draft", cx)
            .child(line(t, i18n::t("inspect.draft.pull"), ""))
            .child(pulls)
            .child(stepper(
                t,
                "least",
                i18n::t("inspect.draft.least"),
                format!("{}°", spell(check.least as f64)),
                move |dir, cx| {
                    vp.update(cx, |v, cx| {
                        let least = (check.least + 0.5 * dir as f32).clamp(0.0, 45.0);
                        v.set_draft(draft::Check { least, ..check }, cx)
                    })
                },
            ))
            .children(draft::Draft::ALL.into_iter().zip(areas).map(|(d, area)| {
                let swatch = match d {
                    draft::Draft::Undercut => striped_swatch(d.rgb()),
                    _ => swatch(d.rgb()),
                };
                let area = crate::prefs::units::current().spell_area(area);
                div().flex().items_center().gap(px(S_2)).child(swatch).child(line(t, i18n::t(d.label()), area).flex_1())
            }))
            .child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("inspect.draft.hint")))
    }

    fn explode_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let card = frame(t, &i18n::t("tool.explode"), "inspect-explode", cx);
        let v = self.viewport.read(cx);
        let Some(now) = v.exploded().cloned() else { return card };
        let room = v.explode_room();
        let pick = |id: &'static str, label: String, on: bool, to: Explode| {
            choice(t, id, label, on).on_click(cx.listener(move |this, _, _, cx| {
                this.viewport.update(cx, |v, cx| v.set_explode(Some(to.clone()), cx));
            }))
        };
        let ways = Way::ALL.into_iter().map(|way| {
            let (id, label) = match way {
                Way::Center => ("way:center", i18n::t("inspect.explode.center")),
                Way::Axis(0) => ("way:x", "X".into()),
                Way::Axis(1) => ("way:y", "Y".into()),
                Way::Axis(_) => ("way:z", "Z".into()),
            };
            pick(id, label, way == now.way, Explode { way, ..now.clone() })
        });
        let all = i18n::t("inspect.explode.all");
        let selected = choice(t, "parts:selected", i18n::t("inspect.explode.selected"), now.parts.is_some());
        let selected = selected.on_click(cx.listener(|this, _, _, cx| {
            this.viewport.update(cx, |v, cx| match (v.explode_picked(), v.exploded().cloned()) {
                (Some(parts), Some(now)) => v.set_explode(Some(Explode { parts: Some(parts), ..now }), cx),
                _ => toast(cx, &i18n::t("inspect.explode.pickTwo")),
            })
        }));
        let wrapped = || div().flex().flex_wrap().gap(px(S_1));
        let (vp, now_at) = (self.viewport.clone(), now.distance);
        let set = Rc::new(move |f: f32, cx: &mut App| {
            let distance = slider_value(0., room, room / 200., f);
            if !knob_moves(0., room, now_at, distance) {
                return;
            }
            vp.update(cx, |v, cx| {
                if let Some(now) = v.exploded().cloned() {
                    v.set_explode(Some(Explode { distance, ..now }), cx);
                }
            });
        });
        let length = crate::prefs::units::current().fmt_length(now.distance as f64);
        card.child(line(t, i18n::t("inspect.explode.direction"), ""))
            .child(wrapped().children(ways))
            .child(line(t, i18n::t("inspect.explode.parts"), ""))
            .child(
                wrapped()
                    .child(pick("parts:all", all, now.parts.is_none(), Explode { parts: None, ..now }))
                    .child(selected),
            )
            .child(line(t, i18n::t("inspect.explode.distance"), length))
            .child(slider(t, "explode-distance", slider_frac(0., room, now.distance), Some(set)))
            .child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("inspect.explode.hint")))
            .child(div().flex().child(self.explode_off(t, cx)))
    }

    fn interference_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let gap = cx.global::<Prefs>().clearance;
        let state = asked(v, Card::Interference).map(|m| m.map(clash::read));
        let lit = selected_bodies(v);
        let mut card = frame(t, &i18n::t("tool.interference"), "inspect-interference", cx)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(S_2))
                    .child(choice(t, "clearance", i18n::t("interference.clearanceMode"), gap.is_some()).on_click(
                        cx.listener(|this, _, _, cx| {
                            prefs(cx, |p| p.clearance = if p.clearance.is_some() { None } else { Some(0.2) });
                            check_interference(&this.viewport, cx);
                        }),
                    ))
                    .child(
                        action(t, "interference:check", "check", i18n::t("inspect.check"), true)
                            .ml_auto()
                            .on_click(cx.listener(|this, _, _, cx| check_interference(&this.viewport, cx))),
                    ),
            )
            .when_some(gap, |d, g| {
                let viewport = self.viewport.clone();
                d.child(stepper(
                    t,
                    "gap",
                    i18n::t("inspect.gap"),
                    crate::prefs::units::current().spell_length(g),
                    move |dir, cx| {
                        prefs(cx, |p| {
                            p.clearance = p.clearance.map(|g| ((g + 0.05 * dir) * 100.0).round().max(5.0) / 100.0)
                        });
                        check_interference(&viewport, cx);
                    },
                ))
            });
        let report = match state {
            Err(line) => return card.child(text(t, FS_SMALL).text_color(t.text_mute).child(line)),
            Ok(None) => return card,
            Ok(Some(r)) => r,
        };
        card = card.child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(clash::summary(&report)));
        for (k, c) in report.rows.iter().enumerate() {
            let on = lit.len() == 2 && lit.contains(&c.a) && lit.contains(&c.b);
            let (a, b) = (c.a.clone(), c.b.clone());
            card = card.child(
                div()
                    .id(ElementId::Name(format!("clash:{k}").into()))
                    .px(px(S_2))
                    .py(px(S_1))
                    .rounded(px(FLOAT_CHIP_RADIUS))
                    .squircle()
                    .border_1()
                    .border_color(if on { t.accent } else { t.line })
                    .when(on, |d| d.bg(t.accent_wash))
                    .cursor_pointer()
                    .child(line(t, c.pair.clone(), c.detail.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let picks = match on {
                            true => Vec::new(),
                            false => vec![Pick::Body { body: a.clone() }, Pick::Body { body: b.clone() }],
                        };
                        this.viewport.update(cx, |v, cx| v.set_selection(picks, cx));
                    })),
            );
        }
        if !report.unchecked.is_empty() {
            card = card.child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(i18n::t("inspect.notChecked")));
            card = card
                .children(report.unchecked.iter().map(|u| text(t, FS_SMALL).text_color(t.text_mute).child(u.clone())));
        }
        let footer = clash::footer(&report, gap);
        card.children(report.note.map(|n| text(t, FS_SMALL).text_color(t.text_mute).child(n)))
            .children(footer.into_iter().map(|l| text(t, FS_SMALL).text_color(t.text_mute).child(l)))
    }

    fn printability_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let s = cx.global::<Prefs>().check.clone();
        let picked = selected_bodies(v);
        let names: Vec<String> = v.bodies().iter().filter(|b| picked.contains(&b.id)).map(|b| b.name.clone()).collect();
        let state = asked(v, Card::Printability).map(|m| m.map(printcheck::read));
        let num =
            |id: &'static str, name: &'static str, value: f64, unit: &str, set: fn(&mut printcheck::Settings, f64)| {
                stepper(t, id, i18n::t(name), format!("{} {unit}", spell(value)), move |dir, cx| {
                    prefs(cx, |p| set(&mut p.check, dir))
                })
            };
        let mut card = frame(t, &i18n::t("inspect.printability"), "inspect-print", cx)
            .child(line(
                t,
                i18n::t("selectionTarget.bodies"),
                if names.is_empty() { i18n::t("properties.allBodies") } else { names.join(", ") },
            ))
            .child(num("nozzle", "inspect.print.nozzle", s.nozzle, "mm", |c, d| {
                c.nozzle = ((c.nozzle + 0.1 * d) * 10.0).round().max(1.0) / 10.0
            }))
            .child(num("layer", "inspect.print.layer", s.layer, "mm", |c, d| {
                c.layer = ((c.layer + 0.05 * d) * 100.0).round().max(5.0) / 100.0
            }))
            .child(num("overhang", "inspect.print.overhangAngle", s.overhang, "°", |c, d| {
                c.overhang = (c.overhang + 5.0 * d).clamp(0.0, 90.0)
            }))
            .child(num("mingap", "inspect.print.smallestGap", s.min_gap, "mm", |c, d| {
                c.min_gap = ((c.min_gap + 0.05 * d) * 100.0).round().max(0.0) / 100.0
            }))
            .child(num("bridge", "inspect.print.longestBridge", s.max_bridge, "mm", |c, d| {
                c.max_bridge = (c.max_bridge + 1.0 * d).max(0.0)
            }))
            .child(
                div().flex().justify_end().child(
                    action(t, "print:check", "check", i18n::t("inspect.check"), true)
                        .on_click(cx.listener(|this, _, _, cx| check_print(&this.viewport, cx))),
                ),
            );
        let report = match state {
            Err(line) => return card.child(text(t, FS_SMALL).text_color(t.text_mute).child(line)),
            Ok(None) => return card,
            Ok(Some(r)) => r,
        };
        card = card.child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(printcheck::summary(&report)));
        card = card.children(report.faults.iter().map(|f| text(t, FS_SMALL).text_color(t.text_mute).child(f.clone())));
        for (bi, (name, findings)) in report.bodies.iter().enumerate() {
            card = card.child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(name.clone()));
            for (k, f) in findings.iter().enumerate() {
                let at = (f.body.clone(), f.face);
                let leave = at.clone();
                let row = div()
                    .id(ElementId::Name(format!("finding:{bi}:{k}").into()))
                    .flex()
                    .gap(px(S_2))
                    .px(px(S_1))
                    .rounded(px(FLOAT_CHIP_RADIUS))
                    .squircle()
                    .cursor_pointer();
                card = card.child(
                    crate::motion::hover_bg(
                        ElementId::Name(format!("finding-bg:{bi}:{k}").into()),
                        row,
                        crate::theme::Rgb::TRANSPARENT,
                        t.hover_wash,
                    )
                    .child(div().pt(px(4.)).child(swatch(f.rgb)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(text(t, FS_SMALL).child(f.title.clone()))
                            .child(text(t, FS_SMALL).text_color(t.text_mute).child(f.place.clone())),
                    )
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        this.viewport.update(cx, |v, cx| match on {
                            true => v.set_highlight(Some(at.clone()), cx),
                            false => v.clear_highlight(&leave, cx),
                        })
                    })),
                );
            }
        }
        card
    }

    fn bed_card(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let shown = v.shown_bodies();
        let size = props::of(shown.iter().map(|b| &**b)).map(|p| p.size());
        let p = cx.global::<Prefs>();
        let (chosen, custom) = (p.bed, p.custom_bed);
        let bed = bedfit::PRESETS.iter().find(|b| b.id == chosen).map_or(custom, |b| b.size);
        let mut beds = div().flex().flex_wrap().gap(px(S_1));
        for b in bedfit::PRESETS
            .iter()
            .map(|b| (b.id, bedfit::label(b.size)))
            .chain([("custom", i18n::t("field.option.custom"))])
        {
            let id = b.0;
            beds = beds.child(
                choice(t, format!("bed:{id}"), b.1, chosen == id).on_click(move |_, _, cx| prefs(cx, |p| p.bed = id)),
            );
        }
        let card =
            frame(t, &i18n::t("inspect.bedFit"), "inspect-bed", cx).child(beds).when(chosen == "custom", |mut d| {
                for (i, name) in ["field.width", "field.depth", "field.height"].into_iter().enumerate() {
                    d = d.child(stepper(
                        t,
                        &format!("bed{i}"),
                        i18n::t(name),
                        format!("{} mm", spell(custom[i])),
                        move |dir, cx| {
                            prefs(cx, |p| {
                                p.custom_bed[i] = (p.custom_bed[i] + 10.0 * dir).clamp(10.0, remembered::MAX_BED)
                            })
                        },
                    ));
                }
                d
            });
        match size {
            None => card.child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("inspect.nothingToFit"))),
            Some(size) => card
                .child(line(t, i18n::t("inspect.model"), format!("{} mm", bedfit::label(size))))
                .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(bedfit::verdict(size, bed))),
        }
    }
}
