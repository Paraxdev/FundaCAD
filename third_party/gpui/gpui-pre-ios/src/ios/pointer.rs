// Added by FundaCAD: a pencil and a mouse, which UIKit reports as touches, press and drag like a mouse.

use std::time::Duration;

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, TouchPhase,
    fingers::{Clicks, exit},
};

#[derive(Default)]
pub(crate) struct Tip {
    clicks: Clicks,
    pressed: Option<(u64, MouseButton, usize)>,
}

impl Tip {
    pub(crate) fn held(&self) -> bool {
        self.pressed.is_some()
    }

    pub(crate) fn step(
        &mut self,
        id: u64,
        phase: TouchPhase,
        position: Point<Pixels>,
        button: MouseButton,
        modifiers: Modifiers,
        now: Duration,
    ) -> Vec<PlatformInput> {
        let moved = |pressed_button| PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, modifiers });
        match phase {
            TouchPhase::Started if self.pressed.is_none() => {
                let click_count = self.clicks.next(position, now);
                self.pressed = Some((id, button, click_count));
                let down = MouseDownEvent { button, position, modifiers, click_count, first_mouse: false };
                vec![moved(None), PlatformInput::MouseDown(down)]
            }
            TouchPhase::Moved => match self.pressed {
                Some((held, button, _)) if held == id => vec![moved(Some(button))],
                _ => Vec::new(),
            },
            TouchPhase::Ended | TouchPhase::Cancelled => match self.pressed {
                Some((held, button, click_count)) if held == id => {
                    self.pressed = None;
                    let up = MouseUpEvent { button, position, modifiers, click_count };
                    vec![moved(Some(button)), PlatformInput::MouseUp(up), exit(modifiers)]
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}
