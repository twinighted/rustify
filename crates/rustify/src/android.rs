//! Android entry point and the bridge to the Kotlin shell.
//!
//! `android_main` is called by the android-activity glue on a thread of its
//! own. Everything that can fail before the event loop (paths, logging, the
//! panic hook) is guarded, and every step is recorded in `last-crash.txt` so a
//! failure on a phone always leaves a reason behind.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use jni::objects::{JClass, JObject, JString, JValue};
use jni::{JavaVM, jni_sig, jni_str};
use rust_glass::winit::platform::android::activity::AndroidApp;

static APP: Mutex<Option<AndroidApp>> = Mutex::new(None);
static DEVICE_NAME: OnceLock<String> = OnceLock::new();

/// A button pressed on the media notification or a headset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediaAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    Seek(i64),
}

static ACTIONS: Mutex<VecDeque<MediaAction>> = Mutex::new(VecDeque::new());

fn crash_files() -> Vec<PathBuf> {
    let mut files = vec![crate::user_data::data_dir().join("last-crash.txt")];
    if let Ok(ext) = std::env::var("RUSTIFY_EXT_DIR") {
        if !ext.is_empty() {
            files.push(PathBuf::from(ext).join("last-crash.txt"));
        }
    }
    files
}

/// Appends a line to `last-crash.txt` and to its mirrored copy in the app's
/// shared `Android/data/io.github.twinighted.rustifymobile/files` folder. Used
/// for failures that happen outside the startup crumbs.
pub(crate) fn crash_note(text: &str) {
    use std::io::Write as _;
    const CAP: u64 = 512 * 1024;
    let line = format!("[N] {text}\n");
    for path in crash_files() {
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > CAP) {
            continue;
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
    log::error!("{text}");
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_owned()
    }
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".into());
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        crash_note(&format!("panic at {location}: {message}"));
        previous(info);
    }));
}

fn with_shell<R>(f: impl FnOnce(&mut jni::Env, &JClass) -> jni::errors::Result<R>) -> Result<R, String> {
    let app = APP
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .ok_or_else(|| "the Android activity is not attached yet".to_string())?;
    // SAFETY: the JavaVM pointer belongs to the process for its whole life.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<R> {
        // SAFETY: unowned local reference owned by the activity.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        let class = jni::refs::LoaderContext::FromObject(&activity).load_class(env, jni_str!("io.github.twinighted.rustifymobile.Shell"), false)?;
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

/// Opens the system app page, where HyperOS keeps battery saver and autostart.
pub(crate) fn open_app_settings() {
    if let Err(e) = shell_void(jni_str!("openAppSettings"), &jni_sig!("()V"), None) {
        log::warn!("openAppSettings failed: {e}");
    }
}

/// Asks Android 13+ for the notification permission, once playback starts.
pub(crate) fn request_notifications() {
    if let Err(e) = shell_void(jni_str!("requestNotifications"), &jni_sig!("()V"), None) {
        log::warn!("requestNotifications failed: {e}");
    }
}

/// The phone's model name, for the player's device label.
pub(crate) fn device_name() -> String {
    DEVICE_NAME
        .get_or_init(|| {
            with_shell(|env, class| {
                let name = env.call_static_method(class, jni_str!("deviceName"), jni_sig!("()Ljava/lang/String;"), &[])?;
                let name = name.l()?;
                if name.is_null() {
                    return Ok(String::new());
                }
                let name = unsafe { JString::from_raw(env, name.as_raw()) };
                let chars = name.mutf8_chars(env)?;
                Ok(chars.to_str().into_owned())
            })
            .unwrap_or_default()
        })
        .clone()
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect::<String>()
}

/// Hands the current track to the media notification and foreground service.
/// Returns false when the service could not be started, so the next pass retries.
#[allow(clippy::too_many_arguments)]
pub(crate) fn media_update(
    playing: bool,
    title: &str,
    artist: &str,
    art_url: &str,
    duration_ms: u64,
    position_ms: u64,
) -> bool {
    let r = with_shell(|env, class| {
        let title = env.new_string(title)?;
        let artist = env.new_string(artist)?;
        let art = env.new_string(art_url)?;
        let ok = env
            .call_static_method(
                class,
                jni_str!("mediaUpdate"),
                jni_sig!("(ZLjava/lang/String;Ljava/lang/String;Ljava/lang/String;JJ)Z"),
                &[
                    JValue::Bool(playing),
                    JValue::Object(&title),
                    JValue::Object(&artist),
                    JValue::Object(&art),
                    JValue::Long(duration_ms as i64),
                    JValue::Long(position_ms as i64),
                ],
            )?
            .z()?;
        Ok(ok)
    });
    match r {
        Ok(ok) => ok,
        Err(e) => {
            log::warn!("mediaUpdate failed: {e}");
            false
        }
    }
}

/// Removes the notification and stops the foreground service.
pub(crate) fn media_stop() {
    if let Err(e) = shell_void(jni_str!("mediaStop"), &jni_sig!("()V"), None) {
        log::warn!("mediaStop failed: {e}");
    }
}

/// Puts a media button press into the action queue and wakes the host.
fn push_action(action: MediaAction) {
    if let Ok(mut q) = ACTIONS.lock() {
        q.push_back(action);
    }
    rust_glass::wake_android_host();
}

pub(crate) fn take_actions() -> Vec<MediaAction> {
    ACTIONS.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default()
}

// ----- native methods called by Java -----

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_mediaAction<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    action: JString<'caller>,
) {
    let _ = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let chars = action.mutf8_chars(env)?;
        let parsed = match chars.to_str().as_ref() {
            "play" => Some(MediaAction::Play),
            "pause" => Some(MediaAction::Pause),
            "toggle" => Some(MediaAction::Toggle),
            "next" => Some(MediaAction::Next),
            "prev" => Some(MediaAction::Previous),
            "stop" => Some(MediaAction::Stop),
            _ => None,
        };
        if let Some(a) = parsed {
            push_action(a);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_Native_mediaSeek<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _class: JClass<'caller>,
    position_ms: jni::sys::jlong,
) {
    let _ = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
        push_action(MediaAction::Seek(position_ms.max(0)));
        Ok(())
    });
}

/// Entry point called by the android-activity glue.
#[allow(improper_ctypes_definitions)]
#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: AndroidApp) {
    let files = app.internal_data_path().map(PathBuf::from);
    if let Some(dir) = &files {
        // The whole app reads its data through this variable on Android.
        // SAFETY: called before any thread of the app reads the environment.
        unsafe {
            std::env::set_var("RUSTIFY_DATA_DIR", dir);
        }
        let tmp = dir.join("tmp");
        let _ = std::fs::create_dir_all(&tmp);
        unsafe {
            std::env::set_var("TMPDIR", &tmp);
        }
        rust_glass::set_android_data_dir(dir.clone());
    }
    if let Some(ext) = app.external_data_path() {
        // The crash log gets a copy here that the listener can open without root.
        let _ = std::fs::create_dir_all(&ext);
        // SAFETY: set before the native loop starts any worker that logs.
        unsafe {
            std::env::set_var("RUSTIFY_EXT_DIR", &ext);
        }
        rust_glass::set_android_external_dir(ext);
    }
    rust_glass::mark_android_start();
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("Rustify"),
    );
    install_panic_hook();
    if let Ok(mut slot) = APP.lock() {
        *slot = Some(app.clone());
    }
    rust_glass::set_splash_mask(include_bytes!("../../../assets/android/splash_waves.r8"), 512, 512);
    rust_glass::crumb("android_main entered; native library loaded");
    log::info!("Rustify Mobile {} starting", env!("CARGO_PKG_VERSION"));

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_android_app(app)));
    let error = match result {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some(e),
        Err(payload) => Some(format!("Rustify stopped with an internal error:\n{}", panic_message(payload))),
    };
    if let Some(reason) = error {
        let report = format!(
            "{reason}\n\nVersion {}\nA startup log is saved in files/last-crash.txt and in Android/data/io.github.twinighted.rustifymobile/files/last-crash.txt.",
            env!("CARGO_PKG_VERSION")
        );
        crash_note(&format!("startup failed: {reason}"));
        rust_glass::show_error(&report);
        // Keep this thread (and the activity's dialog) alive until the user
        // presses Close or the activity is destroyed. 10 minutes is only a
        // safety net for the case where the dialog could not be shown.
        rust_glass::wait_for_android_exit(std::time::Duration::from_secs(600));
        rust_glass::crumb("error screen closed; android_main returning");
    }
}

fn run_android_app(app: AndroidApp) -> Result<(), String> {
    let _ = crate::i18n::init_for_launch();
    crate::i18n::set(crate::i18n::Language::English);
    crate::run_app_android(app)
}
