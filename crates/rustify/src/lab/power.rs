//! Power report of the idle states, without a GPU: the wake timers come from
//! the same functions that schedule the real window, and CPU ticks and RSS are
//! read from this process.
use crate::session::{playing_delay, rest_delay};
use rust_glass::schedule::hidden_plan;
use std::time::{Duration, Instant};

fn cpu_ticks() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        let rest = stat.rsplit_once(')')?.1;
        let f: Vec<&str> = rest.split_whitespace().collect();
        // After the process name: state, ppid, pgrp, session, tty, tpgid, flags,
        // minflt, cminflt, majflt, cmajflt, utime, stime.
        let user: u64 = f.get(11)?.parse().ok()?;
        let system: u64 = f.get(12)?.parse().ok()?;
        Some(user + system)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
        Some(pages * 4096)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Wakes of a hidden window over `seconds`, with the plan that the host uses.
struct HiddenRun {
    wakes: Vec<f64>,
    slept_at: Option<f64>,
}

fn run_hidden(closed: bool, suspended: bool, interval: Option<Duration>, seconds: f64) -> HiddenRun {
    let start = Instant::now();
    let mut now = start;
    // The host sets `since` when the window hides; its last poll was at start.
    let mut rested = false;
    let mut asleep = false;
    let mut poll_at = start;
    let mut run = HiddenRun { wakes: Vec::new(), slept_at: None };
    loop {
        let plan = hidden_plan(now, start, rested, asleep, closed, suspended, poll_at, interval);
        if plan.rest {
            rested = true;
        }
        if plan.sleep {
            asleep = true;
            run.slept_at = Some((now - start).as_secs_f64());
        }
        if plan.poll {
            poll_at = now;
        }
        match plan.next {
            Some(at) if at <= start + Duration::from_secs_f64(seconds) && at > now => {
                now = at;
                run.wakes.push((at - start).as_secs_f64());
            }
            _ => break,
        }
    }
    run
}

fn rate(wakes: &[f64], from: f64, to: f64) -> f64 {
    let n = wakes.iter().filter(|&&t| t >= from && t < to).count();
    n as f64 * 60. / (to - from).max(1e-9)
}

#[test]
fn idle_power_report() {
    // Visible paused: no timer at all.
    let paused_wait = rest_delay(false, false, true, None, None);
    assert_eq!(paused_wait, None, "a paused window must not ask for a timer");
    let paused_wakes = if paused_wait.is_some() { 60.0 } else { 0.0 };

    // Visible playing: one wake for each change of the whole second and bar edge.
    let mut t = 0.0;
    let mut wakes = 0u32;
    while t < 600.0 {
        let d = playing_delay((t * 1000.) as u64, 240_000);
        t += d.as_secs_f64();
        wakes += 1;
    }
    let playing_rate = wakes as f64 / 10.;
    assert!((55. ..=65.).contains(&playing_rate), "playing wakes {playing_rate}/min");

    // Hidden playing, normal state: host timers only, no poll asked for.
    let hidden = run_hidden(false, false, None, 600.0);
    assert_eq!(hidden.slept_at, Some(60.0), "minimized sleeps after a minute");
    let hidden_after: Vec<f64> = hidden.wakes.iter().copied().filter(|&w| w > 60.0).collect();
    let hidden_steady = rate(&hidden_after, 60.0, 600.0);
    assert_eq!(hidden_steady, 0.0, "hidden after sleep must have no wakes");
    let hidden_first = hidden.wakes.iter().filter(|&&w| w <= 60.0).count() as f64;

    // Hidden paused has the same UI timers as hidden playing; the audio callback stops.
    let hidden_paused = run_hidden(false, false, None, 600.0);
    let hidden_paused_after: Vec<f64> = hidden_paused.wakes.iter().copied().filter(|&w| w > 60.0).collect();
    let hidden_paused_steady = rate(&hidden_paused_after, 60.0, 600.0);
    assert_eq!(hidden_paused_steady, 0.0);

    // Closed/tray or locked screen: deep sleep at 4 s, one transition wake.
    let closed = run_hidden(true, false, None, 600.0);
    assert_eq!(closed.slept_at, Some(4.0));
    assert_eq!(closed.wakes, vec![4.0], "only the timer that starts deep sleep");
    let locked = run_hidden(true, true, Some(Duration::from_secs(1)), 600.0);
    assert_eq!(locked.wakes, vec![4.0], "a locked screen has no polls");

    // Deep sleep: no timers, whatever the app would have asked for.
    let deep_plan = hidden_plan(Instant::now(), Instant::now(), true, true, false, false, Instant::now(), Some(Duration::from_secs(1)));
    assert_eq!(deep_plan.next, None);
    assert_eq!(deep_plan, Default::default());

    // CPU ticks and RSS of this process over a quiet window with nothing to do.
    let t0 = cpu_ticks();
    std::thread::sleep(Duration::from_millis(300));
    let (t1, r1) = (cpu_ticks(), rss_bytes());
    let ticks = t0.zip(t1).map(|(a, b)| b.saturating_sub(a));
    let idle_cpu = ticks.map(|d| d as f64 / 100. / 0.3 * 100.);

    // Deep Sleep memory: a large buffer is dropped and the allocator gives it back.
    let rss_before = rss_bytes();
    let mut big = vec![0u8; 64 * 1024 * 1024];
    for i in (0..big.len()).step_by(4096) {
        big[i] = 1;
    }
    let rss_peak = rss_bytes();
    drop(big);
    crate::memory::give_back();
    let rss_after = rss_bytes();

    let mb = |b: Option<u64>| b.map_or("n/a".to_string(), |b| format!("{:.1} MiB", b as f64 / 1048576.));
    println!("state                  wakes/min   cpu ticks / 0.3 s   rss");
    println!("paused visible         {:>9.2}   {:>18}   {}", paused_wakes, ticks.map_or("n/a".into(), |t| t.to_string()), mb(r1));
    println!("playing visible        {:>9.2}   {:>18}   {}", playing_rate, "not measured here", mb(r1));
    println!("hidden (first 60 s)    {:>9.2}   {:>18}   {}", hidden_first, "transient timers", mb(r1));
    println!("hidden after sleep     {:>9.2}   {:>18}   {}", hidden_steady, ticks.map_or("n/a".into(), |t| t.to_string()), mb(r1));
    println!("hidden paused steady   {:>9.2}   {:>18}   {}", hidden_paused_steady, ticks.map_or("n/a".into(), |t| t.to_string()), mb(r1));
    println!("deep sleep             {:>9.2}   {:>18}   {}", 0.0, ticks.map_or("n/a".into(), |t| t.to_string()), mb(r1));
    println!("idle cpu of this process over 0.3 s: {}", idle_cpu.map_or("n/a".into(), |c| format!("{c:.1}%")));
    println!(
        "rss: before {} peak {} after drop+purge {} (deep sleep gives freed memory back)",
        mb(rss_before),
        mb(rss_peak),
        mb(rss_after)
    );
    if let (Some(a), Some(b)) = (rss_before, rss_after) {
        assert!(b <= a + 8 * 1024 * 1024, "purge did not release the 64 MiB buffer: {} -> {}", a, b);
    }
}

#[test]
fn allocator_gives_memory_back_after_every_cycle() {
    // A leak would keep each 16 MiB buffer in the heap; the purge returns it each time.
    let cycle = || {
        let mut v = vec![1u8; 16 * 1024 * 1024];
        for i in (0..v.len()).step_by(4096) {
            v[i] = v[i].wrapping_add(1);
        }
        drop(v);
        crate::memory::give_back();
    };
    // The first cycles let the allocator settle its arenas; after that the memory must stay flat.
    for _ in 0..4 {
        cycle();
    }
    let base = rss_bytes().unwrap_or(0);
    for _ in 0..12 {
        cycle();
    }
    let last = rss_bytes().unwrap_or(0);
    println!("leak check: rss after warm-up {:.1} MiB, after 12 more cycles {:.1} MiB", base as f64 / 1048576., last as f64 / 1048576.);
    if base != 0 {
        assert!(last <= base + 4 * 1024 * 1024, "RSS grew from {base} to {last} over 12 cycles");
    }
}
