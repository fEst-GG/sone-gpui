use super::*;

struct FakeLockedProbe;

impl ClockLockProbe for FakeLockedProbe {
    fn is_locked(&self) -> bool {
        true
    }
}

fn make_gate(clock_probe: Option<Box<dyn ClockLockProbe>>, pre_roll_millis: u32) -> RateChangeGate {
    RateChangeGate::new(
        clock_probe,
        Arc::new(AtomicU32::new(pre_roll_millis)),
        48_000,
    )
}

fn collect_pre_roll(gate: &mut RateChangeGate) -> Vec<u64> {
    let mut chunks = Vec::new();
    gate.write_pre_roll(2_205, |frames| {
        chunks.push(frames);
        Ok::<(), ()>(())
    })
    .unwrap();
    chunks
}

#[test]
fn a_rate_change_pre_rolls_the_set_duration_at_the_new_rate() {
    let mut gate = make_gate(None, 500);
    collect_pre_roll(&mut gate);

    gate.arm(44_100);

    assert_eq!(collect_pre_roll(&mut gate).iter().sum::<u64>(), 22_050);
    assert!(collect_pre_roll(&mut gate).is_empty());
}

#[test]
fn an_interrupted_pre_roll_resumes_where_it_stopped() {
    let mut gate = make_gate(None, 500);
    let mut written_frames = 0;

    let result = gate.write_pre_roll(2_400, |frames| {
        if written_frames > 0 {
            return Err(());
        }
        written_frames += frames;
        Ok(())
    });

    assert_eq!(result, Err(()));
    assert_eq!(written_frames, 2_400);
    assert_eq!(
        collect_pre_roll(&mut gate).iter().sum::<u64>(),
        24_000 - 2_400
    );
}

#[test]
fn a_card_with_a_lock_status_gets_no_pre_roll() {
    let mut gate = make_gate(Some(Box::new(FakeLockedProbe)), 500);
    gate.arm(44_100);

    assert!(collect_pre_roll(&mut gate).is_empty());
    assert!(gate.clock_gate().is_some());
}

#[test]
fn a_changed_duration_applies_at_the_next_rate_change() {
    let pre_roll_millis = Arc::new(AtomicU32::new(0));
    let mut gate = RateChangeGate::new(None, Arc::clone(&pre_roll_millis), 48_000);
    pre_roll_millis.store(1_000, Ordering::Relaxed);
    assert!(collect_pre_roll(&mut gate).is_empty());

    gate.arm(44_100);

    assert_eq!(collect_pre_roll(&mut gate).iter().sum::<u64>(), 44_100);
}
