//! When a hidden or covered window has to wake again. Kept apart from the event
//! loop so that tests can check the timers without a window.

use std::time::{Duration, Instant};

/// Time a covered window waits before it gives back what drawing needs.
pub const REST_AFTER: Duration = Duration::from_secs(20);

/// What a hidden window has to do now, and when its next timer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HiddenPlan {
    /// Run [`App::rest`](crate::app::App::rest).
    pub rest: bool,
    /// Run [`App::sleep`](crate::app::App::sleep).
    pub sleep: bool,
    /// Run [`App::minimized_update`](crate::app::App::minimized_update).
    pub poll: bool,
    /// The next timer after this call, when there is one. A poll that is due
    /// adds its next time in [`poll_due`](Self::poll_due).
    pub next: Option<Instant>,
    /// A poll ran at `now`: its next time is `now + interval`.
    pub poll_due: bool,
}

/// Plans a hidden window. A hidden window sleeps deeply at once, so it asks for no timer
/// and does nothing until a real event brings it back. Only an app that asked for a poll
/// (remote control while hidden) keeps it awake: it gives back drawing at once and wakes
/// only at the polls it asked for. A locked screen has no polls, and after deep sleep
/// nothing is planned.
pub fn hidden_plan(
    now: Instant,
    rested: bool,
    asleep: bool,
    suspended: bool,
    poll_at: Instant,
    interval: Option<Duration>,
) -> HiddenPlan {
    let mut plan = HiddenPlan::default();
    if asleep {
        return plan;
    }
    let polling = interval.filter(|_| !suspended);
    if polling.is_none() {
        plan.sleep = true;
        return plan;
    }
    if !rested {
        plan.rest = true;
    }
    if let Some(dt) = polling {
        let at = poll_at + dt;
        if now >= at {
            plan.poll = true;
            plan.poll_due = true;
        } else {
            plan.next = Some(at);
        }
    }
    plan
}

/// The control flow time after a poll that ran at `now` asked for `interval`.
pub fn after_poll(next: Option<Instant>, now: Instant, interval: Option<Duration>) -> Option<Instant> {
    match interval {
        Some(dt) => {
            let at = now + dt;
            Some(next.map_or(at, |u| u.min(at)))
        }
        None => next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_window_sleeps_at_once_and_has_no_timers() {
        let t0 = Instant::now();
        let s = |n: f64| t0 + Duration::from_secs_f64(n);
        // Minimized, closed or locked, with no poll asked for: deep sleep now, no timer.
        let p = hidden_plan(s(0.), false, false, false, s(0.), None);
        assert_eq!((p.rest, p.sleep, p.poll), (false, true, false));
        assert_eq!(p.next, None);
        // Asleep: nothing, ever, whatever the app would have asked for.
        let p = hidden_plan(s(600.), true, true, false, s(0.), Some(Duration::from_secs(1)));
        assert_eq!(p, HiddenPlan::default());
        // A locked screen sleeps at once even when the app wanted polls.
        let p = hidden_plan(s(0.), false, false, true, s(0.), Some(Duration::from_secs(1)));
        assert!(p.sleep && !p.poll && p.next.is_none());
    }

    #[test]
    fn asks_no_poll_from_a_locked_screen() {
        let t0 = Instant::now();
        let s = |n: f64| t0 + Duration::from_secs_f64(n);
        let p = hidden_plan(s(30.), false, false, true, s(0.), Some(Duration::from_secs(1)));
        assert!(p.sleep);
        assert!(!p.poll && p.next.is_none());
    }

    #[test]
    fn a_poll_due_now_leaves_the_next_to_the_app() {
        let t0 = Instant::now();
        let s = |n: f64| t0 + Duration::from_secs_f64(n);
        // Remote control asked for a poll every 10 s: rest now, wake only for the polls.
        let p = hidden_plan(s(0.), false, false, false, s(0.), Some(Duration::from_secs(10)));
        assert!(p.rest && !p.sleep && !p.poll);
        assert_eq!(p.next, Some(s(10.)));
        let p = hidden_plan(s(10.), true, false, false, s(0.), Some(Duration::from_secs(10)));
        assert!(p.poll && p.poll_due && !p.rest && !p.sleep);
        assert_eq!(p.next, None);
        assert_eq!(after_poll(p.next, s(10.), Some(Duration::from_secs(10))), Some(s(20.)));
        let p = hidden_plan(s(15.), true, false, false, s(10.), Some(Duration::from_secs(10)));
        assert!(!p.poll && !p.poll_due);
        assert_eq!(p.next, Some(s(20.)));
        // When remote control stops asking, the next look puts it to sleep.
        let p = hidden_plan(s(20.), true, false, false, s(10.), None);
        assert!(p.sleep && p.next.is_none());
    }
}
