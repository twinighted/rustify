//! When a hidden or covered window has to wake again. Kept apart from the event
//! loop so that tests can check the timers without a window.

use std::time::{Duration, Instant};

/// Time a hidden window waits before it gives back what drawing needs.
pub const REST_AFTER: Duration = Duration::from_secs(20);
/// Time a closed window or a locked screen waits before it sleeps deeply.
pub const SLEEP_AFTER: Duration = Duration::from_secs(4);
/// Time a minimized window keeps what drawing needs before it sleeps deeply.
pub const SLEEP_MINIMIZED_AFTER: Duration = Duration::from_secs(60);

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

/// Plans the timers of a hidden window. `poll_at` is when the app was last
/// polled (or when the window was hidden), `interval` what it asked for.
///
/// After a deep sleep nothing is planned: only an event wakes the window.
#[allow(clippy::too_many_arguments)]
pub fn hidden_plan(
    now: Instant,
    since: Instant,
    rested: bool,
    asleep: bool,
    closed: bool,
    suspended: bool,
    poll_at: Instant,
    interval: Option<Duration>,
) -> HiddenPlan {
    let mut plan = HiddenPlan::default();
    let mut until: Option<Instant> = None;
    if !rested && !asleep {
        let at = since + REST_AFTER;
        if now >= at {
            plan.rest = true;
        } else {
            until = Some(at);
        }
    }
    if !asleep {
        let after = if closed || suspended { SLEEP_AFTER } else { SLEEP_MINIMIZED_AFTER };
        let at = since + after;
        if now >= at {
            plan.sleep = true;
            // Sleep leaves nothing to rest afterwards.
            until = None;
        } else {
            until = Some(until.map_or(at, |u| u.min(at)));
        }
    }
    if !suspended && !asleep && !plan.sleep && let Some(dt) = interval {
        let at = poll_at + dt;
        if now >= at {
            plan.poll = true;
            plan.poll_due = true;
        } else {
            until = Some(until.map_or(at, |u| u.min(at)));
        }
    }
    plan.next = until;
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
    fn a_hidden_window_only_wakes_for_rest_sleep_and_polls_it_asked_for() {
        let t0 = Instant::now();
        let s = |n: f64| t0 + Duration::from_secs_f64(n);
        // Minimized, playing, no poll asked for: rest at 20 s, deep sleep at 60 s.
        let p = hidden_plan(s(0.), s(0.), false, false, false, false, s(0.), None);
        assert_eq!((p.rest, p.sleep, p.poll), (false, false, false));
        assert_eq!(p.next, Some(s(20.)));
        let p = hidden_plan(s(20.), s(0.), false, false, false, false, s(0.), None);
        assert!(p.rest);
        assert_eq!(p.next, Some(s(60.)));
        // Deep sleep comes before the rest timer and leaves no timer behind.
        let p = hidden_plan(s(60.), s(0.), true, false, false, false, s(0.), None);
        assert!(p.sleep && !p.rest);
        assert_eq!(p.next, None);
        // Asleep: nothing, ever.
        let p = hidden_plan(s(600.), s(0.), true, true, false, false, s(0.), Some(Duration::from_secs(1)));
        assert_eq!(p, HiddenPlan::default());
        // Closed or locked sleeps at 4 s; a locked screen has no polls at all.
        let p = hidden_plan(s(0.), s(0.), false, false, true, true, s(0.), Some(Duration::from_secs(1)));
        assert_eq!(p.next, Some(s(4.)));
        assert!(!p.poll);
    }

    #[test]
    fn the_rest_timer_does_not_outlive_a_deeper_sleep() {
        let t0 = Instant::now();
        let s = |n: f64| t0 + Duration::from_secs_f64(n);
        for now in [4.0, 20.0, 60.0] {
            let p = hidden_plan(s(now), s(0.), false, false, true, false, s(0.), None);
            if p.sleep {
                assert_eq!(p.next, None, "sleeping at {now} must not wake again");
            }
        }
    }

    #[test]
    fn a_poll_due_now_leaves_the_next_to_the_app() {
        let t0 = Instant::now();
        let s = |n: f64| t0 + Duration::from_secs_f64(n);
        let p = hidden_plan(s(30.), s(0.), true, false, false, false, s(0.), Some(Duration::from_secs(10)));
        assert!(p.poll && p.poll_due);
        assert_eq!(p.next, Some(s(60.)));
        assert_eq!(after_poll(p.next, s(30.), Some(Duration::from_secs(10))), Some(s(40.)));
        let p = hidden_plan(s(15.), s(0.), true, false, false, false, s(10.), Some(Duration::from_secs(10)));
        assert!(!p.poll && !p.poll_due);
        assert_eq!(p.next, Some(s(20.)));
    }
}
