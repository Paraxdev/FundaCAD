//! How the Export dialog is drawn: what for as tiles, then only the questions that format has, the rest folded.

use fundacad_client::transfer::export::{ExportFormat, FlatSource, Refinement, UNITS};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;

use super::export::ExportDialog;
use super::export_rows::{
    asks, in_files, info, more, more_summary, of_selected, quality_note, with_files, with_selected, Ask, More, Tile,
    CAD, FLAT, PRINT, VIEW,
};
use super::Shell;
use crate::i18n::{t as text_of, tr};
use crate::motion::{self, layer};
use crate::shell::modal::note;
use crate::theme::{Theme, FS_BODY, FS_MICRO, FS_SMALL, R_MD, R_SM, S_1, S_2, S_3, W_MEDIUM, W_SEMIBOLD};
use crate::ui::field::Kind;
use crate::ui::tokens::{css_shadow, BAR, FS_12, FS_14};
use crate::ui::{icon, text, Button, Choice, Control as _, Field, Segmented, Select};

pub(super) const WIDTH: f32 = 540.;
const LABEL_W: f32 = 128.;
const SELECT_W: f32 = 160.;
/// Room for a focus ring inside the box that clips its height.
const RING_ROOM: f32 = 2.;
/// The longest body name in the All or selected row, a longer one is cut.
const NAME_MAX: usize = 22;

fn format_name(format: ExportFormat) -> String {
    match format {
        ExportFormat::ThreeMfProject => tr!("export.format3mfProject"),
        _ => short_name(format),
    }
}

fn short_name(format: ExportFormat) -> String {
    format.ext().to_uppercase()
}

pub(super) fn cut(name: &str) -> String {
    if name.chars().count() <= NAME_MAX {
        return name.to_owned();
    }
    let head: String = name.chars().take(NAME_MAX - 1).collect();
    format!("{}…", head.trim_end())
}

fn line(t: &Theme, label: impl Into<SharedString>, content: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_3))
        .child(text(t, FS_SMALL).w(px(LABEL_W)).flex_none().text_color(t.text_dim).child(label.into()))
        .child(div().flex_1().min_w_0().flex().child(content))
}

/// A note under a line, on the left edge of its content.
fn under(t: &Theme, id: &'static str, s: String) -> Div {
    div().pl(px(LABEL_W + S_3)).child(note(t, s).debug_selector(move || id.into()))
}

fn focus_ring(t: &Theme) -> Vec<BoxShadow> {
    let mut ring = css_shadow(0., 0., 0., BAR, t.accent);
    ring.inset = true;
    vec![ring]
}

impl Shell {
    fn edit_export(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut ExportDialog)) {
        if let Some(d) = self.export_dialog() {
            f(d);
            cx.notify();
        }
    }

    /// A kit control's pick, which comes with an App instead of this view's context.
    fn export_pick(
        cx: &mut Context<Self>,
        f: impl Fn(&mut ExportDialog, &str) + 'static,
    ) -> impl Fn(&SharedString, &mut Window, &mut App) + 'static {
        let this = cx.weak_entity();
        move |v, _, cx| {
            let _ = this.update(cx, |s, cx| s.edit_export(cx, |d| f(d, v)));
        }
    }

    fn export_tile(&self, t: &Theme, tile: &Tile, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let format = tile.format;
        let id = ElementId::from(("export-format", format as usize));
        let (ink, fg) = if on { (t.accent_hot, t.accent_hot) } else { (t.text_dim, t.text) };
        let rest = t.hover_wash;
        let picked = layer(t.accent_wash, rest);
        let ring = focus_ring(t);
        let el = div()
            .id(id.clone())
            .debug_selector(|| format!("export-format-{}", format.value()))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(S_2))
            .p(px(S_2))
            .rounded(px(R_MD))
            .squircle()
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |s| s.shadow(ring))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_export(cx, |d| d.pick_format(format))))
            .child(icon(tile.icon, FS_14 + S_1, ink))
            .child(
                text(t, FS_BODY)
                    .flex_1()
                    .min_w_0()
                    .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
                    .text_color(fg)
                    .child(format_name(format)),
            );
        motion::hover(id, el, move |d, m| {
            let base = motion::mix(rest, picked, m.on);
            d.bg(motion::mix(base, layer(rest, base.into()), m.hover * (1. - m.on)))
        })
        .on(on)
        .into_any_element()
    }

    fn export_group(&self, t: &Theme, head: String, tiles: &[Tile], now: ExportFormat, cx: &mut Context<Self>) -> Div {
        let tiles: Vec<_> = tiles.iter().map(|x| self.export_tile(t, x, x.format == now, cx)).collect();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .child(text(t, FS_MICRO).text_color(t.text_mute).child(head))
            .child(div().flex().flex_1().gap(px(S_2)).children(tiles))
    }

    fn export_ask(&self, t: &Theme, d: &ExportDialog, ask: Ask, cx: &mut Context<Self>) -> Div {
        let col = || div().flex().flex_col().gap(px(S_1));
        match ask {
            Ask::Quality => {
                let this = cx.weak_entity();
                let presets = [
                    (Refinement::Low, tr!("export.refinement.low")),
                    (Refinement::Medium, tr!("export.refinement.medium")),
                    (Refinement::High, tr!("export.refinement.high")),
                ];
                let seg = presets
                    .iter()
                    .fold(Segmented::new("export-quality", d.settings.refinement.value()), |s, (r, label)| {
                        s.option(r.value(), label.clone())
                    })
                    .on_change(move |v, window, cx| {
                        let picked = presets.iter().find(|(r, _)| r.value() == v.as_ref()).map(|(r, _)| *r);
                        if let Some(r) = picked {
                            let _ = this.update(cx, |s, cx| s.pick_refinement(r, window, cx));
                        }
                    });
                col().child(line(t, tr!("export.quality.title"), seg)).child(under(
                    t,
                    "export-quality-note",
                    quality_note(&d.settings),
                ))
            }
            Ask::Bodies => {
                let selected = match d.start.selected.as_slice() {
                    [_] => cut(&d.start.base),
                    many => tr!("export.scope.selected", n = many.len()),
                };
                let value = if of_selected(&d.scope) { "selected" } else { "all" };
                let seg = Segmented::new("export-bodies", value)
                    .option("all", tr!("export.scope.every"))
                    .option("selected", selected)
                    .on_change(Self::export_pick(cx, |d, v| {
                        d.scope = with_selected(&d.scope, &d.start, v == "selected")
                    }));
                line(t, tr!("export.bodies"), seg)
            }
            Ask::Files => {
                let seg = Segmented::new("export-files", if in_files(&d.scope) { "each" } else { "one" })
                    .option("one", tr!("export.oneFile"))
                    .icon_last("body")
                    .option("each", tr!("export.each"))
                    .icon_last("componentColors")
                    .on_change(Self::export_pick(cx, |d, v| d.scope = with_files(&d.scope, v == "each")));
                line(t, tr!("export.files"), seg)
            }
            Ask::Source => {
                let title = match d.flat() {
                    Some(FlatSource::Face { .. }) => tr!("export.draws"),
                    _ => tr!("tool.sketch"),
                };
                let content = if let [one] = d.sources.as_slice() {
                    text(t, FS_SMALL).truncate().child(one.label().to_owned()).into_any_element()
                } else {
                    let options =
                        d.sources.iter().enumerate().map(|(i, s)| Choice::new(i.to_string(), s.label().to_owned()));
                    let pick = Self::export_pick(cx, |d, v| d.source = v.parse().unwrap_or(d.source));
                    Select::new("export-source", options.collect(), d.source.to_string())
                        .pref()
                        .on_change(pick)
                        .into_any_element()
                };
                line(t, title, content)
            }
        }
    }

    fn export_more_row(&self, t: &Theme, d: &ExportDialog, row: More, cx: &mut Context<Self>) -> Div {
        let field = |id: &'static str, input: &Entity<InputState>, unit: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(Field::number(id).kind(Kind::Pref).input(input.clone()))
                .child(note(t, unit))
        };
        let col = || div().flex().flex_col().gap(px(S_2));
        match row {
            More::Unit => {
                let options = UNITS.iter().map(|u| Choice::new(*u, *u).hint(text_of(&format!("export.unitName.{u}"))));
                let select = Select::new("export-unit", options.collect(), d.settings.unit).pref().on_change(
                    Self::export_pick(cx, |d, v| {
                        if let Some(u) = UNITS.iter().find(|u| **u == v) {
                            d.settings.unit = u;
                        }
                    }),
                );
                line(t, tr!("export.unit"), div().w(px(SELECT_W)).child(select))
            }
            More::Encoding => {
                let seg = Segmented::new("export-encoding", if d.settings.binary { "binary" } else { "ascii" })
                    .option("binary", tr!("export.binary"))
                    .option("ascii", "ASCII")
                    .on_change(Self::export_pick(cx, |d, v| d.settings.binary = v == "binary"));
                line(t, tr!("export.encoding"), seg)
            }
            More::Facets => col()
                .child(line(t, tr!("export.surfaceDeviation"), field("export-surface", &d.surface, "mm")))
                .child(line(t, tr!("export.normalDeviation"), field("export-normal", &d.normal, "°")))
                .child(line(t, tr!("export.maxEdge"), field("export-edge", &d.edge, "mm")))
                .child(under(t, "export-edge-note", tr!("export.maxEdgeHint"))),
            More::Tolerance => col()
                .child(line(t, tr!("export.tolerance"), field("export-tolerance", &d.tolerance, "mm")))
                .child(under(t, "export-tolerance-note", tr!("export.flatHint"))),
        }
    }

    fn export_fold(&self, t: &Theme, d: &ExportDialog, cx: &mut Context<Self>) -> Option<Div> {
        let rows = more(d.settings.format);
        if rows.is_empty() {
            return None;
        }
        let open = d.open;
        let ring = focus_ring(t);
        let el = div()
            .id("export-more")
            .debug_selector(|| "export-more".into())
            .flex()
            .items_center()
            .gap(px(S_1))
            .h(px(t.hit(FS_12 * 2.)))
            .px(px(S_1))
            .mx(px(-S_1))
            .rounded(px(R_SM))
            .squircle()
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |s| s.shadow(ring))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.edit_export(cx, ExportDialog::toggle_more)))
            // Enter exports from anywhere else in the dialog.
            .on_key_down(|e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "enter" {
                    cx.stop_propagation();
                }
            })
            .child(icon(if open { "caretDown" } else { "caretRight" }, FS_12, t.text_dim))
            .child(text(t, FS_SMALL).text_color(t.text_dim).flex_none().child(tr!("stress.setup.more")))
            .when(!open, |h| {
                let sum = note(t, more_summary(&d.settings)).debug_selector(|| "export-summary".into());
                h.child(div().flex_1()).child(sum.truncate())
            });
        let head = motion::hover_bg("export-more", el, crate::theme::Rgb::TRANSPARENT, t.hover_wash);
        let mut col = div().flex().flex_col().gap(px(S_2)).child(head);
        if open {
            col = col.children(rows.into_iter().map(|r| self.export_more_row(t, d, r, cx)));
        }
        Some(col)
    }

    /// The body and the foot's buttons.
    pub(super) fn export_view(
        &self,
        d: &ExportDialog,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Vec<AnyElement>) {
        let now = d.settings.format;
        let two = |a: Div, b: Div| div().flex().gap(px(S_2)).child(a).child(b);
        let flat = if d.sources.is_empty() {
            div()
                .flex()
                .flex_col()
                .gap(px(S_1))
                .child(text(t, FS_MICRO).text_color(t.text_mute).child("2D"))
                .child(note(t, tr!("export.flatNeedsSketch")))
        } else {
            self.export_group(t, "2D".to_owned(), &FLAT, now, cx)
        };
        let tiles = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(S_2))
            .child(self.export_group(t, tr!("export.group.print"), &PRINT, now, cx))
            .child(two(
                self.export_group(t, "CAD".to_owned(), &CAD, now, cx),
                self.export_group(t, tr!("export.group.view"), &VIEW, now, cx),
            ))
            .child(flat);
        let asked = asks(now, &d.scope, &d.start, d.bodies);
        let rest = div()
            .flex()
            .flex_col()
            .gap(px(S_3))
            .px(px(RING_ROOM))
            .pt(px(S_3))
            .pb(px(RING_ROOM))
            .child(note(t, info(&d.settings)).debug_selector(|| "export-info".into()))
            .children(asked.into_iter().map(|a| self.export_ask(t, d, a, cx)))
            .children(self.export_fold(t, d, cx));
        let body = div()
            .id("export-body")
            .debug_selector(|| "export-body".into())
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .child(tiles)
            .child(motion::grow("export-rest", rest, window, cx).mx(px(-RING_ROOM)));
        let cancel = Button::new("export-cancel", tr!("common.cancel"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)));
        let run = Button::new("export-run", tr!("export.run", format = format_name(now)))
            .primary()
            .icon("export")
            .disabled(!d.ready())
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.run_export(window, cx)));
        (body.into_any_element(), vec![cancel.into_any_element(), run.into_any_element()])
    }
}
