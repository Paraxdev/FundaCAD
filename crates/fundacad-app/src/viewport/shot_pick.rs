//! The shot run's `select:` and `light:` steps, which pick by scene index with no pointer: `b<body>`, `f<body>.<face>`
//! and `e<body>.<edge>`, comma separated.

use gpui::{App, Context, Entity, WeakEntity};

use super::Viewport;
use crate::selection::Pick;

thread_local! {
    static VIEWPORT: std::cell::RefCell<Option<WeakEntity<Viewport>>> = const { std::cell::RefCell::new(None) };
}

pub fn hold(viewport: &Entity<Viewport>) {
    VIEWPORT.set(Some(viewport.downgrade()));
}

/// `light` lights the first pick as a hover does, else the picks become the selection.
pub fn run(spec: &str, light: bool, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    v.update(cx, |v, cx| v.shot_picks(spec, light, cx));
}

impl Viewport {
    fn shot_picks(&mut self, spec: &str, light: bool, cx: &mut Context<Self>) {
        let mut picks = Vec::new();
        for token in spec.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let (kind, rest) = token.split_at(1);
            let mut n = rest.split('.').map(|v| v.parse::<usize>().ok());
            let Some(body) = n.next().flatten().and_then(|b| self.scene.bodies.get(b)) else { continue };
            let body = body.source.id.clone();
            let i = n.next().flatten().unwrap_or(0) as u32;
            picks.push(match kind {
                "b" => Pick::Body { body },
                "f" => Pick::Face { body, face: i, point: [0.0; 3], normal: [0.0; 3] },
                "e" => Pick::Edge { body, edge: i, mid: [0.0; 3], dir: None },
                _ => continue,
            });
        }
        if light {
            self.light(picks.into_iter().next(), cx);
        } else {
            self.set_selection(picks, cx);
        }
    }
}
