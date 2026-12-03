use gpui::TestAppContext;

use super::*;

fn store(performance: bool, potato: bool) {
    settings::write(PERFORMANCE_KEY, &performance);
    settings::write(POTATO_KEY, &potato);
}

fn stored() -> (Option<bool>, Option<bool>) {
    (settings::read(PERFORMANCE_KEY), settings::read(POTATO_KEY))
}

#[test]
fn the_stored_flags_read_as_one_mode_and_both_on_is_potato() {
    assert_eq!(current(), RenderMode::Normal, "nothing stored");
    for (performance, potato, mode) in [
        (false, false, RenderMode::Normal),
        (true, false, RenderMode::Performance),
        (false, true, RenderMode::Potato),
        (true, true, RenderMode::Potato),
    ] {
        store(performance, potato);
        assert_eq!(current(), mode, "performance {performance}, potato {potato}");
    }
}

#[test]
fn choosing_a_mode_sets_both_stored_flags() {
    let app = TestAppContext::single();
    for (from, to, flags) in [
        ((true, true), RenderMode::Normal, (false, false)),
        ((false, true), RenderMode::Performance, (true, false)),
        ((true, false), RenderMode::Potato, (false, true)),
        ((true, true), RenderMode::Performance, (true, false)),
    ] {
        store(from.0, from.1);
        app.update(|cx| set(to, cx));
        assert_eq!(stored(), (Some(flags.0), Some(flags.1)), "{from:?} to {to:?}");
        assert_eq!(current(), to);
    }
}

#[test]
fn no_moment_between_the_two_writes_reads_as_normal() {
    for from in [(false, false), (true, false), (false, true), (true, true)] {
        for to in [RenderMode::Performance, RenderMode::Potato] {
            let (mut performance, mut potato) = from;
            let [first, _] = writes(to);
            match first.0 {
                PERFORMANCE_KEY => performance = first.1,
                _ => potato = first.1,
            }
            assert_ne!(RenderMode::from_flags(performance, potato), RenderMode::Normal, "{from:?} to {to:?}");
        }
    }
}
