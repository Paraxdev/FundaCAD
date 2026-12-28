//! A one line text a plugin asks for. It holds what is typed until Enter, a press elsewhere or until the focus leaves,
//! then says it once.

use std::rc::Rc;

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use crate::ui::field::Field;

type Say = Rc<dyn Fn(String, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct TextEntry {
    id: ElementId,
    value: String,
    secret: bool,
    enabled: bool,
    say: Say,
}

struct State {
    input: Entity<InputState>,
    /// The value the plugin holds, told apart from what is being typed.
    held: String,
    say: Say,
    _sub: Subscription,
}

impl TextEntry {
    pub fn new(id: ElementId, value: String, say: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        Self { id, value, secret: false, enabled: true, say: Rc::new(say) }
    }

    pub fn secret(mut self, on: bool) -> Self {
        self.secret = on;
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}

impl State {
    fn new(value: &str, secret: bool, say: Say, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let first = value.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).masked(secret).default_value(first));
        let _sub = cx.subscribe_in(&input, window, |this: &mut Self, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit(window, cx);
            }
        });
        Self { input, held: value.to_owned(), say, _sub }
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.input.read(cx).value().to_string();
        if now != self.held {
            self.held = now.clone();
            let say = self.say.clone();
            window.defer(cx, move |window, cx| say(now, window, cx));
        }
    }
}

impl RenderOnce for TextEntry {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use crate::ui::look::Control as _;
        let Self { id, value, secret, enabled, say } = self;
        let state = {
            let (value, say) = (value.clone(), say.clone());
            window.use_keyed_state(id.clone(), cx, move |window, cx| State::new(&value, secret, say, window, cx))
        };
        state.update(cx, |s, cx| {
            s.say = say;
            if s.held != value {
                s.held = value.clone();
                s.input.update(cx, |i, cx| i.set_value(value, window, cx));
            }
        });
        let input = state.read(cx).input.clone();
        // A press on another control of the panel leaves the focus here, and may take this field off the screen.
        div()
            .on_mouse_down_out(move |_, window, cx| state.update(cx, |s, cx| s.commit(window, cx)))
            .child(Field::new(crate::ui::look::child_id(&id, 0)).input(input).disabled(!enabled))
    }
}
