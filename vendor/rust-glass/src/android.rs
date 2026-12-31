//! Bridge to the Android activity.
//!
//! The Kotlin shell (`io.github.twinighted.rustifymobile.Shell`) calls the
//! static native methods in `Native` to hand insets, lifecycle changes, the
//! Back gesture and shared links to this library. In the other direction this
//! module calls back into `Shell` for messages the system owns: the error
//! screen, toasts, clipboard and opening links.
//!
//! Every call is guarded. A missing activity or a Java exception is turned
//! into an error string and logged, never into a panic.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use jni::objects::{JClass, JObject, JString, JValue};
use jni::{JavaVM, jni_sig, jni_str};

use crate::app::HostEvent;
use crate::input::Event;

static START: OnceLock<Instant> = OnceLock::new();
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static EXT_DIR: OnceLock<PathBuf> = OnceLock::new();
static APP: Mutex<Option<winit::platform::android::activity::AndroidApp>> = Mutex::new(None);
static PROXY: Mutex<Option<winit::event_loop::EventLoopProxy<HostEvent>>> = Mutex::new(None);
static INSETS: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
static FOREGROUND: AtomicBool = AtomicBool::new(true);
static BACK: AtomicBool = AtomicBool::new(false);
static PENDING_URI: Mutex<Option<String>> = Mutex::new(None);
/// Text the Android keyboard committed since the last frame.
pub(crate) enum ImeEvent {
    Text(String),
    Backspace(usize),
    Enter,
}
static IME_EVENTS: Mutex<Vec<ImeEvent>> = Mutex::new(Vec::new());
/// Whether the soft keyboard is on screen, as the window insets report it.
static IME_VISIBLE: AtomicBool = AtomicBool::new(false);
/// Milliseconds since `START` at the last pass through the event loop, or
/// `u64::MAX` before the loop runs / after a resume.
static LAST_BEAT: AtomicU64 = AtomicU64::new(u64::MAX);
/// The loop answered and then went to sleep waiting for input: healthy idle.
static IDLE: AtomicBool = AtomicBool::new(false);
/// The activity is being destroyed for good.
static EXIT: AtomicBool = AtomicBool::new(false);
/// The app reached its full-screen error screen: the watchdog must stand down.
static FAILED: AtomicBool = AtomicBool::new(false);
/// Signalled together with `EXIT`, so the waiting thread sleeps without polling.
static EXIT_SIGNAL: Mutex<bool> = Mutex::new(false);
static EXIT_CV: Condvar = Condvar::new();
/// The first window insets have arrived.
static INSETS_READY: AtomicBool = AtomicBool::new(false);
/// The crash log never grows past this; a fresh one starts each launch.
const CRUMB_CAP: u64 = 512 * 1024;

/// Marks the start of this process's native work. Safe to call more than once.
pub fn android_mark_start() {
    let _ = START.set(Instant::now());
}

/// Remembers the app's private files directory for crash crumbs.
pub fn android_set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// Remembers the app's shared files directory (`Android/data/<package>/files`).
/// A copy of the crash log is mirrored there so the listener can read it without root.
pub fn android_set_external_dir(dir: PathBuf) {
    let _ = EXT_DIR.set(dir);
}

/// Milliseconds since the native activity started.
pub fn android_ms() -> u128 {
    START.get().map_or(0, |t| t.elapsed().as_millis())
}

/// Appends one line to `files/last-crash.txt` and to its copy in the app's
/// shared `Android/data/<package>/files` folder. The Kotlin side writes its own
/// lines to both files too; together they record how far startup got.
pub fn android_crumb(text: &str) {
    let line = format!("+{}ms [R] {text}\n", android_ms());
    if let Some(dir) = DATA_DIR.get() {
        append_log(&dir.join("last-crash.txt"), &line);
    }
    if let Some(dir) = EXT_DIR.get() {
        append_log(&dir.join("last-crash.txt"), &line);
    }
}

fn append_log(path: &std::path::Path, line: &str) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > CRUMB_CAP) {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write as _;
        let _ = f.write_all(line.as_bytes());
    }
}

/// Keeps the activity handle for calls back into Java. Called once when the
/// event loop is built and again when a recreated activity is attached.
pub(crate) fn set_app(app: winit::platform::android::activity::AndroidApp) {
    if let Ok(mut slot) = APP.lock() {
        *slot = Some(app);
    }
}

pub(crate) fn set_proxy(proxy: winit::event_loop::EventLoopProxy<HostEvent>) {
    if let Ok(mut slot) = PROXY.lock() {
        *slot = Some(proxy);
    }
}

fn wake_host() {
    if let Ok(slot) = PROXY.lock()
        && let Some(proxy) = slot.as_ref()
    {
        let _ = proxy.send_event(HostEvent::Wake);
    }
}

/// Asks the event loop to end and waits nothing; the caller decides when.
fn signal_exit() {
    EXIT.store(true, Ordering::Relaxed);
    if let Ok(mut done) = EXIT_SIGNAL.lock() {
        *done = true;
        EXIT_CV.notify_all();
    }
    if let Ok(slot) = PROXY.lock()
        && let Some(proxy) = slot.as_ref()
    {
        let _ = proxy.send_event(HostEvent::Exit);
    }
}

/// Blocks after a fatal error until the user closes the error screen (or the
/// activity is destroyed, or the fallback time runs out). The thread uses no
/// CPU while it waits.
pub(crate) fn wait_for_exit(timeout: Duration) {
    let started = Instant::now();
    let Ok(mut done) = EXIT_SIGNAL.lock() else { return };
    while !*done {
        let Some(left) = timeout.checked_sub(started.elapsed()) else { break };
        match EXIT_CV.wait_timeout(done, left) {
            Ok((guard, _)) => done = guard,
            Err(poisoned) => done = poisoned.into_inner().0,
        }
    }
}

/// Records the last time the native loop was responsive and wakes the
/// Kotlin watchdog only when asked to.
pub(crate) fn beat() {
    let ms = android_ms().min(u64::MAX as u128 - 1) as u64;
    LAST_BEAT.store(ms, Ordering::Relaxed);
    IDLE.store(false, Ordering::Relaxed);
}

/// The loop is healthy and asleep until an event wakes it.
pub(crate) fn set_idle() {
    IDLE.store(true, Ordering::Relaxed);
}

/// True once the first window insets arrived from the activity.
pub(crate) fn insets_ready() -> bool {
    INSETS_READY.load(Ordering::Relaxed)
}

/// Clears the exit flag before a new native loop starts in this process.
pub(crate) fn reset_for_run() {
    EXIT.store(false, Ordering::Relaxed);
    FAILED.store(false, Ordering::Relaxed);
    IDLE.store(false, Ordering::Relaxed);
    LAST_BEAT.store(u64::MAX, Ordering::Relaxed);
    if let Ok(mut done) = EXIT_SIGNAL.lock() {
        *done = false;
    }
}

/// The app hit a fatal error and is showing the error screen: not a hang.
pub(crate) fn mark_failed() {
    FAILED.store(true, Ordering::Relaxed);
}

/// True when the activity is resumed and visible to the user.
pub fn android_foreground() -> bool {
    FOREGROUND.load(Ordering::Relaxed)
}

/// Current window insets in physical pixels: left, top, right, bottom.
pub fn android_insets() -> [i32; 4] {
    [
        INSETS[0].load(Ordering::Relaxed),
        INSETS[1].load(Ordering::Relaxed),
        INSETS[2].load(Ordering::Relaxed),
        INSETS[3].load(Ordering::Relaxed),
    ]
}

/// Takes the most recent URI the system asked us to open, if any.
pub fn android_take_uri() -> Option<String> {
    PENDING_URI.lock().ok().and_then(|mut slot| slot.take())
}

fn with_shell<R>(f: impl FnOnce(&mut jni::Env, &JClass) -> jni::errors::Result<R>) -> Result<R, String> {
    let app = APP
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .ok_or_else(|| "the Android activity is not attached yet".to_string())?;
    // SAFETY: the pointer belongs to the activity for as long as the app lives.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<R> {
        // SAFETY: unowned local reference owned by the activity.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        let class = jni::refs::LoaderContext::FromObject(&activity).load_class(
            env,
            jni_str!("io.github.twinighted.rustifymobile.Shell"),
            false,
        )?;
        f(env, &class)
    })
    .map_err(|e| e.to_string())
}

fn shell_void(method: &jni::strings::JNIStr, sig: &jni::signature::MethodSignature, arg: Option<&str>) -> Result<(), String> {
    with_shell(|env, class| {
        match arg {
            Some(text) => {
                let text = env.new_string(text)?;
                env.call_static_method(class, method, sig, &[JValue::Object(&text)])?;
            }
            None => {
                env.call_static_method(class, method, sig, &[])?;
            }
        }
        Ok(())
    })
}

/// Shows the full-screen English error report with a Share report button.
pub fn android_show_error(message: &str) {
    FAILED.store(true, Ordering::Relaxed);
    let r = shell_void(jni_str!("showError"), &jni_sig!("(Ljava/lang/String;)V"), Some(message));
    if let Err(e) = r {
        log::warn!("showError failed: {e}");
    }
}

/// Shows a short system toast.
pub fn android_toast(message: &str) {
    let r = shell_void(jni_str!("toast"), &jni_sig!("(Ljava/lang/String;)V"), Some(message));
    if let Err(e) = r {
        log::warn!("toast failed: {e}");
    }
}

/// Shows or hides the Android soft keyboard, telling it whether the focused
/// field accepts line breaks.
pub fn android_ime(show: bool, multi: bool) {
    let r = with_shell(|env, class| {
        if show {
            env.call_static_method(
                class,
                jni_str!("showIme"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(multi)],
            )?;
        } else {
            env.call_static_method(class, jni_str!("hideIme"), jni_sig!("()V"), &[])?;
        }
        Ok(())
    });
    if let Err(e) = r {
        log::warn!("ime failed: {e}");
    }
}

/// Opens a web link in the system browser.
pub fn android_open_url(url: &str) {
    let r = shell_void(jni_str!("openUrl"), &jni_sig!("(Ljava/lang/String;)V"), Some(url));
    if let Err(e) = r {
        log::warn!("openUrl failed: {e}");
    }
}

/// Sends the activity to the background (Back on the home screen).
pub fn android_move_to_back() {
    let r = shell_void(jni_str!("moveToBack"), &jni_sig!("()V"), None);
    if let Err(e) = r {
        log::warn!("moveToBack failed: {e}");
    }
}

pub(crate) fn clipboard_set(text: &str) {
    if let Err(e) = shell_void(jni_str!("copyText"), &jni_sig!("(Ljava/lang/String;)V"), Some(text)) {
        log::warn!("copyText failed: {e}");
    }
}

pub(crate) fn clipboard_get() -> Option<String> {
    with_shell(|env, class| {
        let text = env.call_static_method(class, jni_str!("pasteText"), jni_sig!("()Ljava/lang/String;"), &[])?;
        let text = text.l()?;
        if text.is_null() {
            return Ok(None);
        }
        let text = unsafe { JString::from_raw(env, text.as_raw()) };
        let chars = text.mutf8_chars(env)?;
        Ok(Some(chars.to_str().into_owned()))
    })
    .ok()
    .flatten()
}

// ----- native methods called by Java -----

fn set_insets_inner(left: i32, top: i32, right: i32, bottom: i32) {
    let now = [left.max(0), top.max(0), right.max(0), bottom.max(0)];
    let mut changed = false;
    for (slot, v) in INSETS.iter().zip(now) {
        if slot.swap(v, Ordering::Relaxed) != v {
            changed = true;
        }
    }
    if changed {
        wake_host();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_insets<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    left: jni::sys::jint,
    top: jni::sys::jint,
    right: jni::sys::jint,
    bottom: jni::sys::jint,
) {
    let _ = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
        INSETS_READY.store(true, Ordering::Relaxed);
        set_insets_inner(left, top, right, bottom);
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_foreground<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    resumed: bool,
) {
    let _ = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
        FOREGROUND.store(resumed, Ordering::Relaxed);
        if resumed {
            // A new resume starts a new liveness check: no stale heartbeat
            // from before the app went to the background.
            LAST_BEAT.store(u64::MAX, Ordering::Relaxed);
            IDLE.store(false, Ordering::Relaxed);
        }
        wake_host();
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_destroyed<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
) {
    let _ = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
        signal_exit();
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_back<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
) {
    let _ = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
        BACK.store(true, Ordering::Release);
        wake_host();
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_uri<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    uri: JString<'caller>,
) {
    let _ = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let chars = uri.mutf8_chars(env)?;
        let text: String = chars.to_str().into_owned();
        if !text.is_empty()
            && let Ok(mut slot) = PENDING_URI.lock()
        {
            *slot = Some(text);
            drop(slot);
            wake_host();
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_hostAgeMs<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
) -> jni::sys::jlong {
    unowned_env
        .with_env(|_env| -> jni::errors::Result<jni::sys::jlong> {
            // -2: healthy idle (waiting for input), exiting, or on the error
            // screen; -1: not answered yet.
            if FAILED.load(Ordering::Relaxed) || EXIT.load(Ordering::Relaxed) || IDLE.load(Ordering::Relaxed) {
                return Ok(-2);
            }
            let beat = LAST_BEAT.load(Ordering::Relaxed);
            if beat == u64::MAX {
                return Ok(-1);
            }
            let now = android_ms().min(u64::MAX as u128) as u64;
            Ok(now.saturating_sub(beat).min(i64::MAX as u64) as i64)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_imeVisible<'caller>(
    _unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    visible: bool,
) {
    if IME_VISIBLE.swap(visible, Ordering::AcqRel) != visible {
        wake_host();
    }
}

/// Whether the soft keyboard is on screen.
pub(crate) fn ime_visible() -> bool {
    IME_VISIBLE.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_imeText<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    text: JString<'caller>,
) {
    let _ = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let chars = text.mutf8_chars(env)?;
        let text: String = chars.to_str().into_owned();
        if !text.is_empty()
            && let Ok(mut queue) = IME_EVENTS.lock()
        {
            queue.push(ImeEvent::Text(text));
            drop(queue);
            wake_host();
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_imeDelete<'caller>(
    _unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    count: jni::sys::jint,
) {
    if count > 0 {
        if let Ok(mut queue) = IME_EVENTS.lock() {
            queue.push(ImeEvent::Backspace(count as usize));
        }
        wake_host();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_imeEnter<'caller>(
    _unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
) {
    if let Ok(mut queue) = IME_EVENTS.lock() {
        queue.push(ImeEvent::Enter);
    }
    wake_host();
}

/// Takes the keyboard events that arrived since the last frame.
pub(crate) fn take_ime_events() -> Vec<ImeEvent> {
    IME_EVENTS.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
}

/// Wakes the host loop when Kotlin asks for it (media buttons, for example).
pub(crate) fn wake_host_from_java() {
    wake_host();
}

/// Pushes a Back event when Java asked for one. Called by the host.
pub(crate) fn take_event() -> Option<Event> {
    if BACK.swap(false, Ordering::AcqRel) { Some(Event::Back) } else { None }
}

static PRESENTED: AtomicBool = AtomicBool::new(false);

/// Records the first frame that reached the screen, once per process.
pub(crate) fn note_presented() {
    if !PRESENTED.swap(true, Ordering::Relaxed) {
        android_crumb("first frame presented");
    }
}
