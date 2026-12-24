// Added by FundaCAD.
use super::MissedFrame;

const DONE: MissedFrame = MissedFrame { present: false, render: false };
const HIDDEN: MissedFrame = MissedFrame { present: true, render: false };
const LOST: MissedFrame = MissedFrame { present: true, render: true };

#[test]
fn a_frame_that_reached_the_screen_asks_for_nothing_more() {
    assert_eq!(DONE.after(DONE), DONE);
    assert_eq!(HIDDEN.after(DONE), DONE);
    assert_eq!(DONE.after(HIDDEN), HIDDEN);
}

#[test]
fn lost_tiles_need_a_new_scene_even_after_a_present() {
    assert_eq!(LOST.after(DONE), MissedFrame { present: false, render: true });
    assert_eq!(LOST.after(HIDDEN), LOST);
    assert_eq!(DONE.after(LOST), LOST);
}
