use super::*;

fn sample() -> Snapshot {
    let helper = Helper {
        pid: 112,
        start: (560, 1200),
    };
    Snapshot(vec![
        Cursor {
            visible: true,
            helper,
            id: 10,
            x: 0,
            y: 0,
        },
        Cursor {
            visible: true,
            helper,
            id: 11,
            x: 1,
            y: 2,
        },
    ])
}

#[test]
fn confirmation_and_one_stable_owner_are_required() {
    assert_eq!(clear("", false).unwrap_err().code, "CONFIRMATION_REQUIRED");
    assert!(Snapshot::default().revision().is_none());
    let mut ambiguous = sample();
    ambiguous.0[1].helper.pid += 1;
    assert!(ambiguous.revision().is_none());
    for invalid in [Snapshot::default(), ambiguous] {
        assert!(apply("", invalid, || panic!(), |_| panic!()).is_err());
    }
    let mut stopped = vec![];
    apply(
        &sample().revision().unwrap(),
        sample(),
        || Ok(sample()),
        |helper| {
            stopped.push(helper);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(stopped, vec![sample().owner().unwrap()]);
}

#[test]
fn stale_disappearing_moving_or_replaced_targets_are_never_signalled() {
    let revision = sample().revision().unwrap();
    let mut moved = sample();
    moved.0[0].x += 1;
    let mut replaced = sample();
    for item in &mut replaced.0 {
        item.helper.start.1 += 1;
    }
    let mut new_window = sample();
    new_window.0[0].id += 5;
    for changed in [moved, replaced, new_window, Snapshot::default()] {
        assert_ne!(changed.revision().as_ref(), Some(&revision));
        assert_eq!(
            apply(&revision, sample(), || Ok(changed), |_| panic!())
                .unwrap_err()
                .code,
            "CURSOR_CHANGED"
        );
    }
    assert!(apply("stale", sample(), || panic!(), |_| panic!()).is_err());
    assert!(apply(&revision, sample(), || Err(changed()), |_| panic!()).is_err());
    let result = apply(
        &revision,
        sample(),
        || Ok(sample()),
        |_| Err(AppError::new("CURSOR_TIMEOUT", "", "")),
    );
    assert_eq!(result.unwrap_err().code, "CURSOR_TIMEOUT");
}

#[test]
fn automatic_requires_consecutive_orphaned_observations() {
    let mut watch = Watch::default();
    let mut moved = sample();
    moved.0[1].y += 1;
    for _ in 0..3 {
        assert!(watch.observe(&sample(), |_| false).is_none());
    }
    assert!(watch.observe(&sample(), |_| true).is_none());
    assert!(watch.observe(&sample(), |_| false).is_none());
    assert!(watch.observe(&sample(), |_| true).is_none());
    assert!(watch.observe(&Snapshot::default(), |_| true).is_none());
    assert!(watch.observe(&sample(), |_| true).is_none());
    assert!(watch.observe(&moved, |_| true).is_none());
    assert_eq!(watch.observe(&moved, |_| true), moved.revision());
    watch.attempted = moved.owner();
    for _ in 0..3 {
        assert!(watch.observe(&moved, |_| true).is_none());
    }
}

#[test]
fn disabled_by_default_and_preferences_are_local_to_guard() {
    let dir = super::super::temp_dir("guard-cursor-").unwrap();
    proxy::TEST_STATE.with(|s| *s.borrow_mut() = Some(dir.path().to_owned()));
    assert!(!automatic().unwrap());
    set_automatic(true).unwrap();
    assert!(automatic().unwrap());
    set_automatic(false).unwrap();
    assert!(!automatic().unwrap());
    std::fs::write(dir.path().join(PREFERENCE), "not a preference").unwrap();
    assert!(!automatic().unwrap());
    proxy::TEST_STATE.with(|s| *s.borrow_mut() = None);
}

#[test]
fn hidden_overlays_are_manual_only_and_visibility_changes_invalidate_confirmation() {
    let hidden = || {
        let mut s = sample();
        for item in &mut s.0 {
            item.visible = false;
        }
        s
    };
    let snapshot = hidden();
    assert_eq!(snapshot.hidden(), 2);
    let revision = snapshot.revision().unwrap();
    let mut watch = Watch::default();
    for _ in 0..3 {
        assert!(watch.observe(&snapshot, |_| true).is_none());
    }
    assert!(apply(&revision, hidden(), || Ok(sample()), |_| panic!()).is_err());
    apply(&revision, hidden(), || Ok(hidden()), |_| Ok(())).unwrap();
}
