use super::*;

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_class_lasts_as_long_as_its_guard_and_nests() {
    std::thread::spawn(|| {
        let first = os::current();
        assert!(first.is_some());
        {
            let _slow = enter(Class::Background);
            assert_eq!(os::current(), Some(os::of(Class::Background)));
            {
                let _fast = enter(Class::Waited);
                assert_eq!(os::current(), Some(os::of(Class::Waited)));
            }
            assert_eq!(os::current(), Some(os::of(Class::Background)));
        }
        assert_eq!(os::current(), first);
        set(Class::Waited);
        assert_eq!(os::current(), Some(os::of(Class::Waited)));
        assert!(holds(Class::Waited) && !holds(Class::Background));
    })
    .join()
    .unwrap();
}

#[test]
fn a_class_stays_on_its_own_thread() {
    let before = os::current();
    std::thread::spawn(|| set(Class::Background)).join().unwrap();
    assert_eq!(os::current(), before);
}
