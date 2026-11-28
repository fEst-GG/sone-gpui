use super::{forward_launch, RunningInstance};
use std::cell::RefCell;

struct FakeInstance {
    is_running: bool,
    calls: RefCell<Vec<String>>,
}

impl FakeInstance {
    fn new(is_running: bool) -> Self {
        Self {
            is_running,
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl RunningInstance for FakeInstance {
    fn open_uri(&self, uri: &str) -> bool {
        self.calls.borrow_mut().push(format!("open {uri}"));
        self.is_running
    }

    fn raise(&self) -> bool {
        self.calls.borrow_mut().push("raise".to_string());
        self.is_running
    }
}

#[test]
fn a_plain_launch_raises_the_running_instance_and_exits() {
    let instance = FakeInstance::new(true);
    assert!(forward_launch(&instance, None));
    assert_eq!(*instance.calls.borrow(), ["raise"]);
}

#[test]
fn a_deep_link_launch_opens_the_link_in_the_running_instance() {
    let instance = FakeInstance::new(true);
    assert!(forward_launch(&instance, Some("tidal://track/1")));
    assert_eq!(*instance.calls.borrow(), ["open tidal://track/1"]);
}

#[test]
fn a_launch_with_no_running_instance_starts_normally() {
    for deep_link in [None, Some("tidal://track/1")] {
        assert!(!forward_launch(&FakeInstance::new(false), deep_link));
    }
}
