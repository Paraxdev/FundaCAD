//! Sketch labels accept the expression itself so editing a dimension can bind it to a parameter.

use super::{close, scratch, InputState};
use crate::viewport::Viewport;
use gpui::{App, Context, Entity, WeakEntity, Window};
use std::rc::Rc;

type Finish = dyn Fn(&mut Viewport, Option<String>, &mut Context<Viewport>) -> bool;

#[derive(Clone)]
pub(super) struct Dimension {
    view: WeakEntity<Viewport>,
    finish: Rc<Finish>,
}

pub(crate) fn dimension(
    value: &str,
    unit: &str,
    window: &mut Window,
    cx: &mut Context<Viewport>,
    finish: impl Fn(&mut Viewport, Option<String>, &mut Context<Viewport>) -> bool + 'static,
) -> bool {
    let dim = Dimension { view: cx.weak_entity(), finish: Rc::new(finish) };
    scratch(value, unit, crate::ui::pointer_or_middle(window), Some(dim), window, cx)
}

impl Dimension {
    pub(super) fn finish(&self, key: &str, field: &Entity<InputState>, window: &mut Window, cx: &mut App) {
        let text = (key != "✕").then(|| field.read(cx).value().to_string());
        if self.view.update(cx, |v, cx| (self.finish)(v, text, cx)).unwrap_or(true) {
            close();
        }
        window.refresh();
    }
}
