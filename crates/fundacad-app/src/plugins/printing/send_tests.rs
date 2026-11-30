use super::{client, land_heads, Dialog, LogicalSlot, SendJob, ToolheadFilament};

fn head(index: usize) -> ToolheadFilament {
    ToolheadFilament {
        index,
        vendor: String::new(),
        material: "PLA".into(),
        sub_type: String::new(),
        color: "#FFFFFF".into(),
        present: true,
    }
}

fn send(run: u64) -> Option<Dialog> {
    let slot = LogicalSlot { index: 0, name: "Body".into(), color: "#FFFFFF".into(), material: None };
    let mut job = SendJob::new(client::seed().remove(0), "a.gcode".into(), Vec::new(), vec![slot]);
    job.run = run;
    Some(Dialog::Send(Box::new(job)))
}

fn heads_of(dialog: &Option<Dialog>) -> Option<usize> {
    match dialog {
        Some(Dialog::Send(job)) => job.toolheads.as_ref().map(Vec::len),
        _ => None,
    }
}

#[test]
fn toolheads_land_on_the_dialog_that_asked() {
    let mut dialog = send(2);
    assert!(land_heads(&mut dialog, 2, Ok(vec![head(0), head(1)])).is_none());
    assert_eq!(heads_of(&dialog), Some(2));
}

#[test]
fn a_stale_toolhead_read_leaves_a_newer_dialog_alone() {
    let mut dialog = send(2);
    assert!(land_heads(&mut dialog, 1, Ok(vec![head(0)])).is_none());
    assert_eq!(heads_of(&dialog), None, "still waiting on its own read");
    let failed = land_heads(&mut dialog, 1, Err(client::fail(client::Code::Unreachable, "gone")));
    assert!(failed.is_none() && dialog.is_some(), "an old failure does not close the newer dialog");
    let mut list = Some(Dialog::List);
    assert!(land_heads(&mut list, 1, Err(client::fail(client::Code::Unreachable, "gone"))).is_none());
    assert!(matches!(list, Some(Dialog::List)));
}

#[test]
fn a_failed_read_closes_its_own_dialog_with_why() {
    let mut dialog = send(3);
    let e = land_heads(&mut dialog, 3, Err(client::fail(client::Code::Unreachable, "gone"))).unwrap();
    assert_eq!(e.message, "gone");
    assert!(dialog.is_none());
}
