use super::super::code::state::*;
use quartz_widget::{
    Host,
    flyout::{Part, Sheet},
};
use Action::*;

/// Clicked once at 0 and again a second later.
fn confirmed(action: Action, delay: f64) -> (Power, Option<Action>) {
    let mut power = Power::default();
    assert_eq!(power.choose(action, 0.0, delay), None);
    let done = power.choose(action, 1.0, delay);
    (power, done)
}

#[test]
fn each_takes_a_second_click() {
    for action in Action::ALL {
        let (mut power, done) = confirmed(action, 0.0);
        assert_eq!(done, Some(action));
        // It's over then, and the next click is a first one.
        assert_eq!((power.armed(), power.wait(1.0)), (None, None));
        assert_eq!(power.choose(action, 2.0, 0.0), None);
    }
    // Not one of something else, or too late.
    let mut power = Power::default();
    assert_eq!(power.choose(Lock, 0.0, 0.0), None);
    assert_eq!(power.choose(Sleep, 1.0, 0.0), None);
    assert_eq!(power.choose(Lock, 2.0, 0.0), None);
    assert_eq!(power.choose(Lock, 2.0 + CONFIRM, 0.0), None);
    assert_eq!(power.armed(), Some(Lock));
    assert_eq!(power.wait(6.0), Some(2.0));
    assert_eq!(power.go_on(7.9, false), None);
    assert_eq!(power.armed(), Some(Lock));
    assert_eq!(power.go_on(8.0, false), None);
    assert_eq!((power.armed(), power.wait(8.0)), (None, None));
    // Nor one from before the flyout closed.
    power.choose(Lock, 9.0, 0.0);
    power.disarm();
    assert_eq!(power.choose(Lock, 10.0, 0.0), None);
}

#[test]
fn a_double_click_or_any_number_of_them_does_not_confirm() {
    let mut power = Power::default();
    for click in 0..20 {
        assert_eq!(power.choose(Lock, f64::from(click) * 0.3, 0.0), None);
    }
    // After a pause it does.
    assert_eq!(power.choose(Lock, 5.7 + SOONEST, 0.0), Some(Lock));
}

#[test]
fn only_restarting_and_shutting_down_wait() {
    for action in [Lock, Sleep, SignOut, Quit] {
        assert_eq!(confirmed(action, 60.0).1, Some(action));
    }
    for action in [Restart, ShutDown] {
        let (mut power, done) = confirmed(action, 60.0);
        assert_eq!(done, None);
        assert_eq!(power.coming(1.0), Some((action, 60, 1.0)));
        assert_eq!(power.go_on(60.9, false), None);
        assert_eq!(power.coming(60.9).map(|(_, left, _)| left), Some(1));
        assert_eq!(power.go_on(61.0, false), Some(action));
        // Only once.
        assert_eq!(power.go_on(61.0, false), None);
        assert_eq!((power.coming(61.0), power.wait(61.0)), (None, None));
    }
}

#[test]
fn it_wakes_up_once_a_second_and_only_while_something_is_coming() {
    assert_eq!(Power::default().wait(5.0), None);
    let (power, _) = confirmed(ShutDown, 2.5);
    // Two and a half are shown as 3, then 2 and 1.
    let mut now = 1.0;
    let mut shown = Vec::new();
    while let Some((_, left, _)) = power.coming(now).filter(|(_, left, _)| *left > 0) {
        shown.push((left, power.wait(now).unwrap()));
        now += power.wait(now).unwrap();
    }
    assert_eq!(shown, [(3, 0.5), (2, 1.0), (1, 1.0)]);
    assert_eq!(now, 3.5);
    assert_eq!(power.wait(9.0), Some(0.0));
}

#[test]
fn it_is_never_done_late() {
    let pending = || confirmed(Restart, 60.0).0;
    assert_eq!(pending().go_on(61.0 + LATE, false), Some(Restart));
    // The PC slept through it, whether that's heard of first or not.
    for (now, woke) in [(61.1 + LATE, false), (9000.0, true), (61.5, true)] {
        let mut power = pending();
        assert_eq!(power.go_on(now, woke), None);
        assert_eq!(power.coming(now), None);
        assert!(power.problem.as_ref().unwrap().contains("restart"));
        assert_eq!(power.go_on(now, false), None);
        // It's said until something else is clicked.
        power.choose(Lock, now, 0.0);
        assert_eq!(power.problem, None);
    }
    // One that woke in time goes on.
    let mut power = pending();
    assert_eq!(power.go_on(30.0, true), None);
    assert_eq!(power.go_on(61.0, false), Some(Restart));
}

#[test]
fn what_is_coming_can_be_cancelled_or_changed() {
    let (mut power, _) = confirmed(ShutDown, 60.0);
    // Another one that's only clicked once, or done meanwhile, leaves it alone.
    power.choose(Lock, 5.0, 60.0);
    assert_eq!(power.choose(Lock, 6.0, 60.0), Some(Lock));
    power.choose(Restart, 7.0, 10.0);
    assert_eq!(power.says(), Some("Shutting down"));
    assert_eq!(power.choose(Restart, 8.0, 10.0), None);
    assert_eq!(power.coming(8.0), Some((Restart, 10, 1.0)));
    // The flyout closing doesn't matter to it.
    power.disarm();
    assert_eq!(power.says(), Some("Restarting"));
    power.cancel();
    assert_eq!((power.go_on(18.0, false), power.wait(18.0)), (None, None));
}

#[test]
fn the_flyout_says_what_a_click_does() {
    let find = |sheet: &Sheet, id: &str| sheet.find(id).cloned();
    let mut power = Power::default();
    let usual = power.sheet(0.0, 14.0);
    let acts = |sheet: &Sheet| {
        let acts = sheet.parts.iter().filter_map(|part| part.act.clone());
        acts.collect::<Vec<_>>()
    };
    assert_eq!(acts(&usual), Action::ALL.map(|action| Host::act(action.name())));
    // Nothing moves on the first click.
    power.choose(ShutDown, 0.0, 60.0);
    let armed = power.sheet(0.0, 14.0);
    assert_eq!(armed.height, usual.height);
    let button = |sheet: &Sheet| find(sheet, "use Shut down").unwrap();
    assert_eq!(button(&armed).rect, button(&usual).rect);
    assert_eq!(button(&armed).name, "Shut down. Click again to confirm");
    assert_eq!(button(&usual).name, "Shut down");
    assert_eq!(find(&armed, "again Lock"), None);
    // The way out comes first, and the time goes on in place.
    power.choose(ShutDown, 1.0, 3605.0);
    let coming = power.sheet(1.0, 14.0);
    assert_eq!(acts(&coming)[0], Host::act(CANCEL));
    let left = |now| find(&power.sheet(now, 14.0), "left").unwrap();
    assert_eq!(left(1.0).name, "Shutting down in 1:00:05");
    assert_eq!(left(3600.0).name, "Shutting down in 0:06");
    assert!(left(1.0).is_like(&left(3600.0)));
    assert!(coming.height > usual.height);
    for sheet in [&usual, &armed, &coming] {
        let inside = |part: &Part| {
            part.rect.x >= 0.0
                && part.rect.end() <= sheet.width
                && part.rect.bottom() <= sheet.height
        };
        assert!(sheet.parts.iter().all(inside));
        let mut ids: Vec<_> = sheet.parts.iter().map(|part| &part.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), sheet.parts.len());
    }
}
