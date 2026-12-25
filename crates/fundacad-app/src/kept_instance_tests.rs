use gpui_wgpu::{KeptInstance, WgpuContext};

fn take(kept: &mut KeptInstance<u32>, made: &mut u32) -> u32 {
    kept.get(|| {
        *made += 1;
        *made
    })
}

#[test]
fn the_instance_changes_only_after_ten_failed_recoveries_and_at_most_three_times() {
    let (mut kept, mut made) = (KeptInstance::new(), 0);
    let mut failed = |kept: &mut KeptInstance<u32>, times| {
        (0..times).for_each(|_| kept.recovery_failed());
        take(kept, &mut made)
    };
    assert_eq!((failed(&mut kept, 0), failed(&mut kept, 9)), (1, 1));
    kept.recovered();
    assert_eq!((failed(&mut kept, 9), failed(&mut kept, 1)), (1, 2));
    assert_eq!((failed(&mut kept, 10), failed(&mut kept, 10), failed(&mut kept, 1000)), (3, 4, 4));
}

#[cfg(windows)]
#[test]
fn windows_hands_out_one_graphics_instance() {
    assert!(WgpuContext::instance(None) == WgpuContext::instance(None));
}
