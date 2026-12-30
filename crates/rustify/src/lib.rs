//! Rustify: an independent native Spotify client.
//!
//! The desktop app starts through `main.rs`. On Android the activity loads this crate as
//! `librustify.so` and enters through `android_main`.
mod appearance;
mod apple;
#[cfg(not(target_os = "android"))]
mod apple_devices;
mod artist_modal;
#[cfg(windows)]
mod autostart;
mod chrome;
#[cfg(not(target_os = "android"))]
mod connect;
#[cfg(target_os = "android")]
#[path = "connect_stub.rs"]
mod connect;
mod cover_cache;
mod cover_view;
mod credits;
mod css;
mod debug_info;
#[cfg(not(target_os = "android"))]
mod device_names;
mod devices;
mod dj;
mod equalizer;
mod feed;
mod friends;
mod glass;
#[cfg(not(target_os = "android"))]
mod hotkeys;
mod i18n;
mod icons;
#[cfg(not(target_os = "android"))]
mod instance;
#[cfg(feature = "lab")]
mod lab;
mod media;
#[cfg(not(target_os = "android"))]
mod mini;
mod mixer;
mod mix_ui;
mod mobile;
mod model;
mod stage;
mod sung;
mod verse;
use rust_glass::winit::window::{Fullscreen, Window};
#[cfg(any(not(windows), test))]
mod canvas_codec;
mod changes;
mod library;
mod memory;
mod menus;
mod motion;
mod native;
mod offline;
mod pace;
mod pages;
mod picture;
mod playback;
mod proxy;
mod session;
mod shows;
#[cfg(windows)]
mod setup;
mod shell;
#[cfg(not(target_os = "android"))]
mod shortcuts;
#[cfg(target_os = "android")]
#[path = "shortcuts_stub.rs"]
mod shortcuts;
mod sidebar;
mod skin;
mod sparks;
#[cfg(test)]
mod smoke;
mod spotify;
mod themes;
mod toolbar;
mod song_tempo;
mod transpose;
#[cfg(not(target_os = "android"))]
mod tray;
mod ui_kit;
#[cfg(not(target_os = "android"))]
mod updater;
mod worker;

// Android has no desktop tray, updater, global hotkeys, Discord IPC or mini window.
// Keep only the names the shared modules call, so none of the desktop implementations
// are compiled into the phone build.
#[cfg(target_os = "android")]
mod tray {
    use rust_glass::context::Waker;
    // A recreated activity has a new event-loop waker; the newest one must replace the old one.
    static WAKER: std::sync::Mutex<Option<Waker>> = std::sync::Mutex::new(None);
    pub fn set_waker(waker: Option<Waker>) {
        if let Ok(mut slot) = WAKER.lock() {
            *slot = waker;
        }
    }
    pub fn wake() {
        if let Ok(slot) = WAKER.lock() {
            if let Some(waker) = slot.as_ref() {
                waker.wake();
            }
        }
    }
    pub fn status(_tip: &str, _playing: bool) {}
    pub fn liked(_liked: Option<bool>) {}
    pub fn refresh_language() {}
    pub fn refresh_icon() {}
    pub fn shutdown() {}
}

#[cfg(target_os = "android")]
mod hotkeys {
    pub struct Hotkeys;
}

// Device renaming and Connect device rows are desktop UI; the shared back/modals still ask for these.
#[cfg(target_os = "android")]
impl Desk {
    pub fn stop_renaming(&mut self, _ctx: &mut Context) -> bool {
        false
    }
}
#[cfg(target_os = "android")]
impl Extras {
    pub fn device_name<'a>(&'a self, device: &'a connect::DeviceView) -> &'a str {
        &device.name
    }
}

#[cfg(target_os = "android")]
mod mini {
    use super::*;
    #[derive(Default)]
    pub struct MiniArtwork;
    impl MiniArtwork {
        pub fn clear(&mut self, _ctx: &mut Context) {}
    }
    #[derive(Default)]
    pub struct MiniWindow;
    impl MiniWindow {
        pub fn active(&self) -> bool {
            false
        }
    }
    impl Desk {
        pub fn can_mini_player(&self) -> bool {
            false
        }
    }
}

#[cfg(target_os = "android")]
mod updater {
    use super::*;

    pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

    fn parse_version(raw: &str) -> ((u32, u32, u32), bool, Vec<(bool, u64, String)>) {
        let raw = raw.trim().trim_start_matches(['v', 'V']);
        let raw = raw.split('+').next().unwrap_or("");
        let (core, preview) = raw.split_once('-').map_or((raw, None), |(core, p)| (core, Some(p)));
        let mut parts = core.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        let mut part = || parts.next().unwrap_or(0);
        let names = preview.into_iter().flat_map(|p| p.split('.')).map(|name| match name.parse() {
            Ok(n) => (false, n, String::new()),
            Err(_) => (true, 0, name.to_string()),
        });
        ((part(), part(), part()), preview.is_none(), names.collect())
    }

    pub(super) fn version_newer(latest: &str, current: &str) -> bool {
        parse_version(latest) > parse_version(current)
    }

    /// Used by the theme gallery; it is not an update check.
    pub(super) fn http_client(seconds: u64) -> Result<reqwest::blocking::Client, String> {
        reqwest::blocking::ClientBuilder::from(rustify_core::proxy::client_builder())
            .user_agent(format!("Rustify/{CURRENT_VERSION}"))
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(seconds))
            .build()
            .map_err(|e| format!("network client: {e}"))
    }

    /// Self-update does not exist on Android; the APK is installed by the phone.
    #[derive(Default)]
    pub struct Updater;
    impl Updater {
        pub fn check(&mut self, _manual: bool) {}
        #[cfg(any(test, feature = "lab"))]
        pub fn preview_offer(&mut self, _version: &str, _size: u64) {}
        pub fn visible(&self) -> bool {
            false
        }
        pub fn dismiss(&mut self, _now: f64) {}
        pub fn show(&mut self, _ctx: &mut Context, _reduce: bool) -> bool {
            false
        }
    }

    #[derive(Default)]
    pub struct News;
    impl News {
        pub fn startup() -> Option<Self> {
            None
        }
        #[cfg(any(test, feature = "lab"))]
        pub fn preview() -> Self {
            Self
        }
        pub fn visible(&self) -> bool {
            false
        }
        pub fn show(&mut self, _ctx: &mut Context) -> bool {
            false
        }
    }

    pub(super) fn two_buttons(ui: &mut Ui, a: Rect, label: &str) -> (Rect, Rect) {
        let w = (ui.ctx.measure(label, 17., Weight::Semibold).x + 30.).ceil().clamp(130., 196.);
        (sub(a, 0., 306., w, 58.), sub(a, w + 12., 306., a.width() - w - 12., 58.))
    }
    pub(super) fn update_primary(
        ui: &mut Ui,
        slot: Rect,
        label: &str,
        _downloading: bool,
        _progress: f32,
        _paused: bool,
    ) -> bool {
        button(ui, "update-primary", slot, label, None, 17., Tone::Main, true)
    }
    pub(super) fn update_secondary(ui: &mut Ui, slot: Rect, label: &str) -> bool {
        button(ui, "update-secondary", slot, label, None, 17., Tone::Main, false)
    }
}

use motion::Move;
use i18n::{format_count, format_duration_long, tf, tr};
use model::*;
use rust_glass::{input::Key, prelude::*, widgets::press::PressEffect};
#[cfg(not(target_os = "android"))]
use rust_glass::context::HostCommand;
#[cfg(not(target_os = "android"))]
use rustify_core::discord;
use rustify_core::{
    actions, canvas,
    catalog::*,
    downloads::{canonical_uri, OfflineKind, OfflineManifest, OfflinePlaylist},
    local_files, login, lyrics,
    podcast::{self, ShowPage},
    user_data::{self, Preferences},
    ApiClient, AudioCache, AuthSession, Pathfinder, SpClient, SpotifyError,
};
use rustify_player::{Player, PlayerCommand, PlayerState, RepeatMode, EQ_BANDS, EQ_MAX_DB};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use ui_kit::*;
use worker::{DownloadOutcome, Event, Jobs};

enum Auth {
    Checking,
    Start(&'static str),
    Waiting {
        code: String,
        url: String,
        base: String,
        end: Instant,
    },
    Ready(AuthSession, Box<session::DeskPreload>),
    Approved(login::StoredSession),
}
struct Rustify {
    #[cfg(windows)]
    start_minimized: bool,
    window: Option<Arc<Window>>,
    auth: Auth,
    /// Whether the last connect attempt started the browser device flow.
    auth_device: bool,
    rx: mpsc::Receiver<Auth>,
    task: Option<tokio::task::JoinHandle<()>>,
    desk: Option<Desk>,
    glow: Option<ImageId>,
    login_since: Option<f64>,
    /// The proxy form of the sign-in screen, while it is open.
    proxy: Option<proxy::Form>,
    css: css::CssWatcher,
    /// See [`display_scale`]. `None` until there was a monitor to measure.
    display: Option<f32>,
    /// Saved interface settings used before the account session is ready.
    stored_zoom: i8,
    stored_reduce: bool,
    stored_skin: Option<Skin>,
    mini: mini::MiniWindow,
}
/// The smallest window the layout is made for, in points.
#[cfg(not(target_os = "android"))]
const MIN_SIZE: (f32, f32) = (760., 540.);
/// The smallest screen the phone layout is made for, in points.
#[cfg(target_os = "android")]
const MIN_SIZE: (f32, f32) = (340., 560.);
/// The interface at 100 %, compared to the points its layout is counted in.
const USUAL: f32 = 1.07;
/// How much larger that is on a monitor with `points` along its short side. Monitors grow with
/// their resolution, but only about half as fast: 1.15 for QHD and 1.41 for 4K without scaling.
fn display_scale(points: f32) -> f32 {
    (points / 1080.).sqrt().clamp(1., 1.5)
}
fn signed_out() -> PathBuf {
    user_data::data_dir().join("signed-out")
}
impl Rustify {
    /// Measures the monitor of the window. Returns whether that changes how large things are.
    fn measure_display(&mut self) -> bool {
        let Some(w) = &self.window else { return false };
        // Wayland tells which monitor a window is on once it is there, so the first look guesses.
        let guess = cfg!(target_os = "linux") && self.display.is_none();
        let monitor = w.current_monitor().or_else(|| guess.then(|| w.available_monitors().next())?);
        // On Windows winit panics when asked for the size of a monitor that was just unplugged.
        let Some(m) = monitor.filter(|m| !cfg!(windows) || m.refresh_rate_millihertz().is_some()) else { return false };
        let size = m.size();
        let display = display_scale(size.width.min(size.height) as f32 / w.scale_factor() as f32);
        self.display.replace(display) != Some(display)
    }
    #[cfg(not(target_os = "android"))]
    fn on_screen(&self) -> bool {
        self.window.as_ref().is_some_and(|w| w.is_visible() != Some(false) && w.is_minimized() != Some(true))
    }
    #[cfg(not(target_os = "android"))]
    fn sync_tray_visibility(&self) {
        tray::set_visible(self.on_screen());
    }
    #[cfg(not(target_os = "android"))]
    fn pump_tray(&mut self, ctx: &mut Context) {
        let mut show = false;
        let mut hide = false;
        let mut quit = false;
        while let Some(command) = tray::next() {
            match command {
                tray::Command::Show => show = true,
                tray::Command::Hide => hide = true,
                tray::Command::Quit => quit = true,
                tray::Command::Toggle => {
                    if let Some(d) = self.desk.as_mut() {
                        d.toggle()
                    }
                }
                tray::Command::ToggleLike => {
                    if let Some(d) = self.desk.as_mut() {
                        if let Some(t) = d.audio.now_playing.clone() {
                            d.like(ctx, &t)
                        }
                    }
                }
                tray::Command::Next => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(1)
                    }
                }
                tray::Command::Previous => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(-1)
                    }
                }
            }
        }
        if let Some(d) = self.desk.as_mut() {
            d.pump_hotkeys(ctx)
        }
        if quit {
            ctx.host_commands.push(HostCommand::Close);
        } else if show {
            let there = self.on_screen();
            ctx.show_window();
            tray::set_visible(true);
            if there {
                // A click in the Dock only brings it to the front.
            } else if let Some(d) = self.desk.as_mut() {
                d.v.transition = Transition::Reveal;
                d.v.transition_at = -1.;
                d.v.entered = -1.;
                d.v.prev_route = None;
                d.v.prev_page = None;
                d.v.loading_done = None;
                d.v.loading_since = None;
            } else {
                self.login_since = None;
            }
        } else if hide {
            ctx.hide_window();
            tray::set_visible(false);
        }
    }
    #[cfg(target_os = "android")]
    fn pump_tray(&mut self, _ctx: &mut Context) {}
    /// Everything that is quick. The slow rest is in `closed`, once the window is gone.
    fn shutdown(&mut self) {
        if let Some(d) = self.desk.as_mut() {
            d.save();
            d.player.stop();
            #[cfg(not(target_os = "android"))]
            if let Some(r) = &d.presence {
                r.clear()
            }
            d.media = None;
            d.hotkeys = None;
        }
        tray::shutdown();
    }
    fn poll_auth(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Auth::Ready(s, preload) => {
                    let t = Instant::now();
                    self.adopt_desk(Desk::new_preloaded(s, *preload));
                    log::info!("startup: desk built on the UI thread in {} ms", t.elapsed().as_millis());
                }
                Auth::Approved(s) => {
                    if login::save_stored_session(&s).is_ok() {
                        let _ = std::fs::remove_file(signed_out());
                        self.connect(false);
                    } else {
                        self.auth =
                            Auth::Start(tr("Can’t save the session. Check disk permissions."))
                    }
                }
                e => self.auth = e,
            }
        }
    }
    /// Applies the parts of a new [`Desk`] that are thread-local to the UI thread.
    fn adopt_desk(&mut self, mut d: Desk) {
        // `Desk::new_preloaded` runs the small JSON and player setup on the UI thread,
        // but disk data came from a worker thread. CSS colours are thread-local, so set
        // them again here and rebuild the look that depends on them.
        i18n::set(d.extra.language.unwrap_or_default());
        css::set_colors(d.extra.palette().copied().unwrap_or_default());
        css::set_backdrop(d.extra.theme_choice("background") == "From the theme", false);
        rustify_core::spclient::set_audio_quality(d.extra.audio_quality);
        // Desktop integrations do not exist on the phone: keep their shared state off and the
        // Connect receiver idle so none of them starts work on Android.
        #[cfg(target_os = "android")]
        {
            d.extra.no_connect = true;
            d.extra.no_keys = false;
            d.extra.hotkeys = false;
            d.extra.discord = false;
            d.hotkeys = None;
            d.connect.enable(false);
        }
        let skin = d.extra.skin.unwrap_or_default();
        #[cfg(not(feature = "lab"))]
        {
            d.look = Look::of(skin);
        }
        #[cfg(feature = "lab")]
        {
            d.look = if skin == Skin::Glass { lab::look() } else { Look::of(skin) };
        }
        self.desk = Some(d);
        self.login_since = None;
        self.proxy = None;
        self.auth = Auth::Checking;
    }
    fn connect(&mut self, device: bool) {
        // Only pairing is cut off. A check of the saved login may be about to store a new token,
        // and the old one is worth nothing then.
        if let Some(t) = self.task.take().filter(|_| self.auth_device) {
            t.abort()
        }
        self.auth_device = device;
        let (tx, rx) = mpsc::channel();
        self.rx = rx;
        self.auth = Auth::Checking;
        self.task = Some(tokio::spawn(async move {
            let t = Instant::now();
            let event = if !device {
                // Read settings and the offline manifest beside the network check, off the UI thread.
                let preload = tokio::task::spawn_blocking(session::preload_desk_data);
                let session = AuthSession::from_default().await;
                let preload = match preload.await {
                    Ok(p) => p,
                    Err(_) => session::preload_desk_data(),
                };
                let event = match session {
                    Ok(s) => {
                        log::info!("startup: sign-in restored in {} ms", t.elapsed().as_millis());
                        Auth::Ready(s, Box::new(preload))
                    }
                    // A saved login that merely couldn't be checked is still good.
                    Err(e)
                        if login::poll_retryable(&e)
                            && login::load_stored_session().is_some() =>
                    {
                        Auth::Start(tr("Couldn't reach Spotify. Check your connection."))
                    }
                    Err(_) => Auth::Start(tr("Connect your Spotify account to get started.")),
                };
                event
            } else {
                Self::pair(&tx).await
            };
            let _ = tx.send(event);
            tray::wake();
        }));
    }
    async fn pair(tx: &mpsc::Sender<Auth>) -> Auth {
        let Ok(d) = login::start_device_login(login::DEFAULT_SCOPES).await else {
            return Auth::Start(tr("Couldn’t request a code. Try again."));
        };
        let end = Instant::now() + Duration::from_secs(d.expires_in.min(3600));
        let _ = tx.send(Auth::Waiting {
            code: d.user_code,
            url: if d.verification_uri_complete.is_empty() {
                d.verification_uri.clone()
            } else {
                d.verification_uri_complete
            },
            base: d.verification_uri,
            end,
        });
        tray::wake();
        let mut wait = Duration::from_secs(d.interval.clamp(1, 60));
        loop {
            tokio::time::sleep(wait).await;
            if Instant::now() >= end {
                break;
            }
            match login::poll_device_token(&d.device_code).await {
                Ok(login::DevicePoll::Pending) => (),
                Ok(login::DevicePoll::SlowDown) => wait += login::SLOW_DOWN,
                Ok(login::DevicePoll::Denied) => {
                    return Auth::Start(tr("Request declined. You can try again."))
                }
                Ok(login::DevicePoll::Expired) => break,
                Ok(login::DevicePoll::Approved(mut session)) => {
                    session.username = login::fetch_current_username(&session.access_token).await;
                    return Auth::Approved(session);
                }
                // One lost request must not throw away a code that is still valid.
                Err(e) if login::poll_retryable(&e) => (),
                Err(_) => {
                    return Auth::Start(tr("Couldn't verify this code. Check your connection."))
                }
            }
        }
        Auth::Start(tr("Your code expired. Request a new one."))
    }
    fn login_screen(&mut self, ctx: &mut Context) {
        use updater::{update_primary, update_secondary};
        let t = if ctx.theme.reduce_motion {
            1.
        } else {
            stage::phase(ctx.time, *self.login_since.get_or_insert(ctx.time), 0.36)
        };
        if t < 1. {
            ctx.request_repaint();
        }
        // Stay clear of the status bar, cutout and keyboard on a phone.
        let safe = chrome::insets(ctx);
        let usable = Rect {
            min: vec2(ctx.screen.min.x + safe.left, ctx.screen.min.y + safe.top),
            max: vec2(ctx.screen.max.x - safe.right, ctx.screen.max.y - safe.floor()),
        };
        welcome_panel("sign", usable, t, 0.).show(ctx, |ui| {
            let a = ui.available();
            let w = a.width();
            // The sign-in panel is narrower on a phone. Its form stacks in one column then.
            let narrow = w < 430.;
            let start = self.proxy.is_none() && matches!(self.auth, Auth::Start(_));
            let (secondary, primary) = updater::two_buttons(ui, a, if start { tr("Retry") } else { tr("Cancel") });
            if let Some(form) = &mut self.proxy {
                welcome_header(ui, tr("Proxy settings"), "", t, false);
                let typing = if narrow {
                    text_snug(ui, sub(a, 0., 98., w, 24.), tr("Proxy type"), 15., Weight::Medium, WHITE);
                    form.mode(ui, sub(a, 0., 124., w, 36.));
                    let typing = form.typing;
                    ui.in_rect("proxy", sub(a, 0., 170., w, 122.), |ui| form.fields(ui));
                    typing
                } else {
                    text_snug(ui, sub(a, 0., 124., w - 276., 36.), tr("Proxy type"), 15., Weight::Medium, WHITE);
                    form.mode(ui, sub(a, w - 266., 124., 266., 36.));
                    // Escape first leaves the field. That happens while it is drawn, so ask before.
                    let typing = form.typing;
                    ui.in_rect("proxy", sub(a, 0., 172., w, 122.), |ui| form.fields(ui));
                    typing
                };
                let applied = ui.add_enabled(form.ready(), |ui| update_primary(ui, primary, tr("Apply and reconnect"), false, 0., false)) && form.apply(ui.ctx);
                if applied || update_secondary(ui, secondary, tr("Cancel")) || !typing && ui.ctx.input.take_key(Key::Escape) {
                    self.proxy = None
                }
                if applied && !(signed_out().exists() && matches!(self.auth, Auth::Start(_))) {
                    // A saved login may only have needed a way to Spotify.
                    self.connect(self.auth_device && login::load_stored_session().is_none())
                }
                return;
            }
            match &self.auth {
                Auth::Waiting {
                    code,
                    url,
                    base,
                    end,
                } => {
                    welcome_header(
                        ui,
                        tr("Connect Spotify"),
                        tr("Enter this code on the Spotify pairing page."),
                        t,
                        false,
                    );
                    let code_box = if narrow { sub(a, 0., 147., w, 68.) } else { sub(a, 80., 147., w - 160., 68.) };
                    surface(ui, code_box, 21., 0.25);
                    center_snug(ui, code_box.shrink(8.), code, if narrow { 31. } else { 36. }, Weight::Bold, ACCENT);
                    center_snug(
                        ui,
                        sub(a, 0., 222., w, 26.),
                        base,
                        14.,
                        Weight::Medium,
                        WHITE,
                    );
                    if update_primary(ui, primary, tr("Open in browser"), false, 0., false)
                        && url.starts_with("https://")
                    {
                        ui.ctx
                            .host_commands
                            .push(rust_glass::context::HostCommand::OpenUrl(url.clone()))
                    }
                    let secs = end.saturating_duration_since(Instant::now()).as_secs();
                    center_snug(
                        ui,
                        sub(a, 0., 249., w, 28.),
                        &tf(
                            "Waiting for approval  ·  {time}",
                            &[("time", &format!("{}:{:02}", secs / 60, secs % 60))],
                        ),
                        14.,
                        Weight::Medium,
                        MUTED,
                    );
                    ui.ctx.request_repaint_after(Duration::from_millis(250));
                    if update_secondary(ui, secondary, tr("Cancel"))
                        || ui.ctx.input.take_key(Key::Escape)
                    {
                        if let Some(task) = self.task.take() {
                            task.abort()
                        }
                        self.rx = mpsc::channel().1;
                        self.auth = Auth::Start(tr("Sign in when you’re ready."));
                    }
                }
                Auth::Start(msg) => {
                    welcome_header(ui, tr("Welcome to Rustify"), msg, t, false);
                    let retry = !signed_out().exists();
                    center_snug(
                        ui,
                        sub(a, 0., 178., w, 32.),
                        tr("Sign in through your browser"),
                        18.,
                        Weight::Semibold,
                        WHITE,
                    );
                    center_snug(
                        ui,
                        sub(a, 0., 213., w, 28.),
                        tr("Use a one-time code to link this device to Spotify."),
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                    let slot = if retry {
                        primary
                    } else {
                        sub(a, 0., 306., w, 58.)
                    };
                    if update_primary(ui, slot, tr("Sign in with Spotify"), false, 0., false) {
                        self.connect(true)
                    } else if retry && update_secondary(ui, secondary, tr("Retry")) {
                        if self.auth_device || login::load_stored_session().is_none() {
                            self.connect(true)
                        } else {
                            self.connect(false)
                        }
                    }
                }
                _ => {
                    welcome_header(ui, tr("Rustify"), tr("Connecting to Spotify…"), t, true);
                    ui.in_rect("busy", sub(a, w * 0.5 - 14., 210., 28., 28.), |ui| {
                        ui.spinner();
                    });
                    ui.ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            if !matches!(self.auth, Auth::Waiting { .. }) {
                let label = tr("Proxy settings");
                let size = ui.ctx.measure(label, 14., Weight::Semibold).x + 36.;
                if pill(ui, "proxy-settings", sub(a, (w - size) * 0.5, 255., size, 34.), label, None, false) {
                    self.proxy = Some(proxy::Form::default())
                }
            }
        });
    }
}
impl Rustify {
    /// The chosen version of the interface. `None` before the first choice.
    fn skin(&self) -> Option<Skin> {
        let skin = self.desk.as_ref().map_or(self.stored_skin, |d| d.extra.skin);
        // The phone has one look, the agreed one, and needs no chooser.
        #[cfg(target_os = "android")]
        {
            Some(skin.unwrap_or(Skin::Glass))
        }
        #[cfg(not(target_os = "android"))]
        {
            skin
        }
    }
    fn apply_skin(&self, ctx: &mut Context) {
        let skin = self.skin().unwrap_or_default();
        css::set_skin(skin);
        fonts(ctx, skin);
        Look::of(skin).apply(ctx)
    }
}
/// The least time between two frames that the listener wants.
fn chosen_limit(d: &Desk) -> Option<Duration> {
    if d.extra.eco { Some(Duration::from_micros(33333)) } else { d.extra.fps_limit.interval() }
}
impl App for Rustify {
    fn zoom(&self) -> f32 {
        // The mini player is small whatever the size of everything else.
        if self.mini.active() {
            return 1.;
        }
        // Spotify's 100 % is about a step smaller than the glass layout's usual size.
        let usual = if cfg!(target_os = "android") {
            // Phone points already match the density of the screen.
            1.
        } else {
            match self.skin() {
                Some(Skin::Spotify) => USUAL * 0.9,
                // As large as everything else on a Mac.
                Some(Skin::Apple) => 1.,
                _ => USUAL,
            }
        };
        usual
            * self.display.unwrap_or(1.)
            * self
                .desk
                .as_ref()
                .map_or_else(|| zoom(self.stored_zoom), |d| zoom(d.extra.zoom))
    }
    fn decorations(&self) -> bool {
        !chrome::OWN_FRAME && !cfg!(target_os = "android")
    }
    fn corner_radius(&self) -> f32 {
        // DWM rounds the window on Windows. Phones fill their screen.
        if cfg!(any(windows, target_os = "macos", target_os = "android")) {
            0.
        } else {
            14.
        }
    }
    fn see_through(&self) -> bool {
        // Keep the window itself opaque; macOS Apple Music uses a split transparent
        // sidebar layer via `see_through_left` so the main Metal layer stays opaque.
        false
    }
    fn see_through_left(&self) -> (f32, bool) {
        if !cfg!(target_os = "macos") || self.mini.active() {
            return (0.0, true);
        }
        match self.desk.as_ref() {
            Some(d) if css::apple() => (apple::SIDE, !d.v.apple.bright),
            None if self.stored_skin == Some(Skin::Apple) => (apple::SIDE, true),
            _ => (0.0, true),
        }
    }
    fn minimized_interval(&self) -> Option<Duration> {
        // The phone pauses the activity in the background; the audio engine and media
        // service keep playback alive without waking the UI thread.
        #[cfg(target_os = "android")]
        {
            None
        }
        #[cfg(not(target_os = "android"))]
        {
            Some(Duration::from_millis(if self.desk.as_ref().is_some_and(Desk::remote_ab_active) { 125 } else { 400 }))
        }
    }
    #[cfg(not(target_os = "android"))]
    fn minimized_update(&mut self) {
        self.poll_auth();
        self.sync_tray_visibility();
        let window = self.window.clone();
        if let Some(d) = &mut self.desk {
            let a = d.player.snapshot();
            d.poll_remote_ab_minimized(&a);
            d.local = a.clone();
            d.mix_tick();
            if let Some(media) = &mut d.media {
                d.v.media_error = media.sync(&a).is_err();
            }
            if d.v.connect_remote.is_empty() {
                d.audio = a;
            }
            d.sleep_poll(None);
            d.sync_discord();
            d.sync_tray();
            if let Some(w) = window.as_deref() {
                d.sync_window_title(w)
            }
            d.drop_pictures()
        }
    }
    #[cfg(target_os = "android")]
    fn minimized_update(&mut self) {}
    fn rest(&mut self, ctx: &mut Context) {
        if let Some(d) = &mut self.desk {
            d.movie.release_video(ctx);
            d.art.rest(ctx);
        }
    }
    fn sleep(&mut self, ctx: &mut Context) {
        self.glow = None;
        if let Some(d) = &mut self.desk {
            d.v.app_icons = None;
            d.movie.release_video(ctx);
            d.v.mini_artwork.clear(ctx);
            #[cfg(target_os = "android")]
            d.save();
            d.art.sleep();
        }
        memory::give_back()
    }
    fn awake(&mut self, ctx: &mut Context) {
        self.glow = Some(glow(ctx))
    }
    fn loading(&self) -> bool {
        self.desk.as_ref().is_some_and(|d| !d.art.settled())
    }
    fn frame_limit(&self) -> Option<Duration> {
        // `None` is the least of all.
        self.desk.as_ref().and_then(|d| chosen_limit(d).max(d.pace.interval().filter(|_| !d.extra.no_tune && !d.extra.eco)))
    }
    fn host_window(&mut self, w: Arc<Window>) {
        chrome::native_frame(&w, true);
        chrome::follow_screen(&w);
        chrome::window_menu();
        icons::follow(&w);
        #[cfg(not(target_os = "android"))]
        {
            tray::init(w.clone());
            tray::set_visible(true);
        }
        #[cfg(windows)]
        if self.start_minimized {
            chrome::show_minimized(&w);
        }
        self.css.set_window(w.clone());
        self.window = Some(w);
        self.measure_display();
        #[cfg(target_os = "android")]
        if let Some(d) = self.desk.as_mut() {
            d.player.set_foreground(true);
        }
    }
    fn window_dropped(&mut self) {
        self.window = None;
        self.css.clear_window();
        #[cfg(not(target_os = "android"))]
        {
            self.mini = mini::MiniWindow::default();
            tray::set_visible(false);
        }
        #[cfg(target_os = "android")]
        if let Some(d) = self.desk.as_mut() {
            // Save the position before the phone may freeze or kill the background process.
            d.save();
            d.player.set_foreground(false);
        }
    }
    fn woken(&mut self, ctx: &mut Context) {
        self.pump_tray(ctx);
        // A covered window gets no frames, and the next song still needs its transition.
        if let Some(d) = self.desk.as_mut() {
            d.transport_woken();
            if let Some(w) = self.window.as_deref() {
                d.sync_window_title(w)
            }
        }
    }
    fn closed(&mut self) {
        if let Some(d) = &self.desk {
            d.connect.close()
        }
    }

    fn setup(&mut self, ctx: &mut Context) {
        tray::set_waker(ctx.waker());
        ctx.theme.dark = true;
        ctx.theme.accent = ACCENT;
        ctx.theme.body_size = 15.;
        ctx.theme.scroll_bars = true;
        let fonts_at = Instant::now();
        load_fonts(ctx);
        log::info!("startup: bundled fonts loaded in {} ms", fonts_at.elapsed().as_millis());
        self.apply_skin(ctx);
        ctx.theme.reduce_motion = self.stored_reduce;
        ctx.quality = Quality::Reduced;
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        self.glow = Some(glow(ctx));
        if !signed_out().exists() {
            self.connect(false)
        }
    }
    /// Android draws only when something happens: input, a player change, a worker reply or
    /// an animation. The desktop builds keep their idle poll below.
    #[cfg(target_os = "android")]
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        ctx.text.set_locale(i18n::current().glyphs());
        if self.measure_display() {
            ctx.request_repaint()
        }
        self.poll_auth();
        // A Spotify link from the launcher, browser or another app opens once the desk exists.
        // Before sign-in it stays pending until the desk is built.
        #[cfg(target_os = "android")]
        if self.desk.is_some() {
            if let Some(uri) = media::take_intent_uri() {
                if let Some(d) = self.desk.as_mut() {
                    d.open(ctx, &uri);
                }
            }
        }
        if let Some(d) = self.desk.as_mut() {
            let limit = chosen_limit(d);
            d.pace.feed(info, limit, ctx.time);
        }
        self.css
            .set_enabled(self.desk.as_ref().is_some_and(|d| d.extra.custom_css));
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        ctx.clear_color = ctx.clear_color.alpha(1.);
        ctx.set(Id::new("apple-sheet-right"), 0.0f32);
        if let Some(w) = self.window.as_deref() {
            icons::follow(w);
            chrome::match_skin(w)
        }
        let window_active = self.window.as_ref().is_some_and(|w| w.has_focus());
        if let Some(d) = self.desk.as_mut() {
            d.friends.focused = window_active;
        }
        if self.skin().is_none() {
            if let Some(d) = self.desk.as_mut() {
                d.tick(ctx)
            }
            background(ctx, self.glow.unwrap(), 0x8056fa);
            if let Some(skin) = skin::choose(ctx) {
                self.stored_skin = Some(skin);
                match self.desk.as_mut() {
                    Some(d) => d.set_skin(ctx, skin),
                    None => skin::store(skin),
                }
            }
        } else if let Some(d) = self.desk.as_mut() {
            d.tick(ctx);
            d.sync_android_media();
            d.shell(ctx, self.glow.unwrap());
            d.windows(self.window.as_deref());
            d.copy_debug_info(ctx, self.window.as_deref(), info);
            d.share(ctx, self.window.as_deref());
            if d.v.logout {
                if std::fs::write(signed_out(), b"").is_ok() && login::logout().is_ok() {
                    let _ = rustify_core::catalog_cache::clear();
                    self.stored_zoom = d.extra.zoom;
                    self.stored_reduce = d.extra.reduce;
                    self.stored_skin = d.extra.skin;
                    d.extra.local_recent.clear();
                    d.extra.hidden_recent.clear();
                    d.shutdown(ctx);
                    self.desk = None;
                    self.auth = Auth::Start(tr("Sign in to listen on this device."));
                } else {
                    d.v.logout = false;
                    let _ = std::fs::remove_file(signed_out());
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t sign out. Try again."))
                }
            }
            if let Some(d) = self.desk.as_mut().filter(|d| d.v.reconnect) {
                self.stored_zoom = d.extra.zoom;
                self.stored_reduce = d.extra.reduce;
                self.stored_skin = d.extra.skin;
                d.shutdown(ctx);
                self.desk = None;
                self.connect(false);
            }
        } else {
            self.apply_skin(ctx);
            background(ctx, self.glow.unwrap(), 0x8056fa);
            self.login_screen(ctx)
        }
        if let Some(w) = &self.window {
            chrome::controls(ctx, w)
        }
    }
    #[cfg(not(target_os = "android"))]
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        // While the player is not built yet, wake more often so sign-in and setup finish promptly.
        ctx.request_repaint_after(Duration::from_millis(if self.desk.is_none() { 80 } else { 400 }));
        ctx.text.set_locale(i18n::current().glyphs());
        if self.measure_display() {
            ctx.request_repaint()
        }
        self.sync_tray_visibility();
        self.poll_auth();
        if let Some(d) = self.desk.as_mut() {
            d.pump_hotkeys(ctx);
            let limit = chosen_limit(d);
            d.pace.feed(info, limit, ctx.time);
        }
        self.css
            .set_enabled(self.desk.as_ref().is_some_and(|d| d.extra.custom_css));
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        ctx.clear_color = ctx.clear_color.alpha(1.);
        ctx.set(Id::new("apple-sheet-right"), 0.0f32);
        if let Some(w) = self.window.as_deref() {
            icons::follow(w);
            self.mini.observe(w);
            if !self.mini.active() {
                chrome::match_skin(w)
            }
        }
        let mut drew_mini = false;
        let window_active = !self.mini.active() && self.window.as_ref().is_some_and(|w| w.has_focus());
        if let Some(d) = self.desk.as_mut() {
            d.friends.focused = window_active;
        }
        if self.skin().is_none() {
            if let Some(d) = self.desk.as_mut() {
                d.tick(ctx)
            }
            background(ctx, self.glow.unwrap(), 0x8056fa);
            if let Some(skin) = skin::choose(ctx) {
                self.stored_skin = Some(skin);
                match self.desk.as_mut() {
                    Some(d) => d.set_skin(ctx, skin),
                    None => skin::store(skin),
                }
            }
        } else if let Some(d) = self.desk.as_mut() {
            d.tick(ctx);
            if self.mini.active() && !d.can_mini_player() {
                if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            if self.mini.active() {
                drew_mini = true;
                if let Some(w) = self.window.as_deref() {
                    if !ctx.input.down {
                        chrome::compact_controls(w, mini::on_corner(ctx))
                    }
                    if self.mini.settle(w) {
                        ctx.request_repaint_after(Duration::from_millis(50))
                    }
                }
                d.apply_look(ctx);
                if let Some(action) = d.mini_ui(ctx, self.glow.unwrap(), self.mini.lyrics_open()) {
                    if action == mini::MiniAction::Restore {
                        if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                        d.v.mini_artwork.clear(ctx);
                        d.v.mini_lyrics.clear();
                        ctx.set_focus(None);
                        ctx.request_repaint();
                    } else if action == mini::MiniAction::Move {
                        if let Some(w) = self.window.as_deref().filter(|_| ctx.hand_off_press()) {
                            let _ = w.drag_window();
                        }
                    } else if let mini::MiniAction::Pull(corner) = action {
                        if let Some(w) = self.window.as_deref() { self.mini.pull(w, corner) }
                    } else if action == mini::MiniAction::Lyrics {
                        if let Some(w) = self.window.as_deref() { self.mini.toggle_lyrics(w); }
                        ctx.request_repaint();
                    } else {
                        d.mini_action(action, ctx.time);
                    }
                }
            } else {
                d.shell(ctx, self.glow.unwrap());
                if std::mem::take(&mut d.v.mini_requested) && d.can_mini_player() {
                    if let Some(w) = self.window.as_deref() {
                        if self.mini.enter(w) {
                            d.v.search_history_open = false;
                            d.v.editing = false;
                            ctx.set_focus(None);
                            ctx.request_repaint();
                        }
                    }
                }
            }
            d.windows(self.window.as_deref());
            d.copy_debug_info(ctx, self.window.as_deref(), info);
            d.share(ctx, self.window.as_deref());
            if d.v.logout {
                if std::fs::write(signed_out(), b"").is_ok() && login::logout().is_ok() {
                    let _ = rustify_core::catalog_cache::clear();
                    if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                    d.v.mini_artwork.clear(ctx);
                    d.v.mini_lyrics.clear();
                    self.stored_zoom = d.extra.zoom;
                    self.stored_reduce = d.extra.reduce;
                    self.stored_skin = d.extra.skin;
                    d.extra.local_recent.clear();
                    d.extra.hidden_recent.clear();
                    d.shutdown(ctx);
                    self.desk = None;
                    #[cfg(windows)]
                    tray::thumbnail::status(None);
                    self.auth = Auth::Start(tr("Sign in to listen on this device."));
                } else {
                    d.v.logout = false;
                    let _ = std::fs::remove_file(signed_out());
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t sign out. Try again."))
                }
            }
            if let Some(d) = self.desk.as_mut().filter(|d| d.v.reconnect) {
                self.stored_zoom = d.extra.zoom;
                self.stored_reduce = d.extra.reduce;
                self.stored_skin = d.extra.skin;
                d.shutdown(ctx);
                self.desk = None;
                self.connect(false);
            }
        } else {
            if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
            self.apply_skin(ctx);
            background(ctx, self.glow.unwrap(), 0x8056fa);
            self.login_screen(ctx)
        }
        if drew_mini {
            chrome::no_controls()
        } else if let Some(w) = &self.window {
            chrome::controls(ctx, w)
        }
        self.mini.finish_frame(ctx, drew_mini);
    }
    fn file_dropped(&mut self, ctx: &mut Context, p: &std::path::Path) {
        if let Some(d) = self.desk.as_mut() {
            if p.is_dir() {
                d.add_folder(p.to_string_lossy().into_owned());
                d.go_local()
            } else if local_files::is_audio_file(p) {
                d.add_file(p);
                d.go_local()
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("css")) {
                d.add_theme(ctx, p)
            } else {
                ctx.toast(Some(Icon::Warning), tr("This file type can’t be played"))
            }
        }
    }
    #[cfg(target_os = "android")]
    fn close_requested(&mut self, _ctx: &mut Context) -> bool {
        // No tray or mini window: closing the activity leaves the audio service in charge.
        self.shutdown();
        true
    }
    #[cfg(not(target_os = "android"))]
    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        if self.mini.active()
            && !tray::exiting()
            && self.desk.as_ref().is_none_or(|d| !d.updater.installed && !d.updater.restarting())
        {
            if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
            if let Some(d) = self.desk.as_mut() {
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            ctx.set_focus(None);
            ctx.request_repaint();
            return false;
        }
        let minimize = self.desk.as_ref().is_none_or(|d| {
            d.extra.close_behavior == CloseBehavior::MinimizeToTray
                && !d.updater.installed
                && !d.updater.restarting()
        });
        if tray::enabled() && !tray::exiting() && minimize {
            ctx.hide_window();
            tray::set_visible(false);
            return false;
        }
        self.shutdown();
        true
    }
}
/// The name of the desktop file and the icon on Linux. Wayland finds both by the id of the window.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const APP_ID: &str = "io.github.davidonchik.Rustify";

fn run_app(#[cfg(target_os = "android")] android: rust_glass::winit::platform::android::activity::AndroidApp) -> Result<(), String> {
    let started = Instant::now();
    #[cfg(windows)]
    if let Some(result) = setup::startup() {
        return result;
    }
    // Desktop only: a second launch hands over to the running window.
    #[cfg(not(target_os = "android"))]
    let handoff = std::env::args_os()
        .skip(1)
        .any(|arg| arg.to_str() == Some("--replace-instance"));
    #[cfg(windows)]
    rustify_core::time_zone::set_platform_lookup(native::time_zone);
    #[cfg(windows)]
    let startup = autostart::Mode::from_arg(
        std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(std::ffi::OsStr::to_str),
    );
    #[cfg(windows)]
    let background = startup != autostart::Mode::Off;
    #[cfg(not(any(windows, target_os = "android")))]
    let background = false;
    #[cfg(not(target_os = "android"))]
    let instance = match instance::acquire(handoff, background) {
        instance::Start::First(guard) => guard,
        instance::Start::Existing => return Ok(()),
    };
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    runtime.enable_all();
    // The Poco X8 has four big and four small cores. Four network workers and at most six
    // blocking decoders use the big cores for latency and let image decoding spread over the
    // rest without an unbounded thread pool. Desktop keeps its existing runtime.
    #[cfg(target_os = "android")]
    {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        runtime
            .worker_threads((cores / 2).clamp(2, 4))
            .max_blocking_threads(6);
    }
    #[cfg(not(target_os = "android"))]
    runtime.worker_threads(4);
    let rt = runtime.build().map_err(|e| e.to_string())?;
    let entered = rt.enter();
    log::info!("startup: tokio runtime ready in {} ms", started.elapsed().as_millis());
    #[cfg(target_os = "android")]
    rust_glass::android_crumb(&format!("tokio runtime ready in {} ms", started.elapsed().as_millis()));
    let read_at = Instant::now();
    let mut stored = std::fs::read(user_data::data_dir().join("interface.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<model::Extras>(&b).ok());
    log::info!("startup: interface settings read in {} ms", read_at.elapsed().as_millis());
    #[cfg(target_os = "android")]
    rust_glass::android_crumb(&format!("interface settings read in {} ms", read_at.elapsed().as_millis()));
    icons::set(stored.as_ref().map_or_else(Default::default, |e| e.icon));
    if let Some(e) = &mut stored {
        themes::convert(e);
        css::set_colors(e.palette().copied().unwrap_or_default());
        css::set_backdrop(e.theme_choice("background") == "From the theme", false);
        themes::start(e)
    }
    let app = Rustify {
        #[cfg(windows)]
        start_minimized: startup == autostart::Mode::Minimized,
        window: None,
        auth: Auth::Start(tr("Sign in to listen on this device.")),
        auth_device: false,
        rx: mpsc::channel().1,
        task: None,
        desk: None,
        glow: None,
        login_since: None,
        proxy: None,
        css: css::CssWatcher::new(css::default_css_path()),
        display: None,
        stored_zoom: stored.as_ref().map_or(0, |e| e.zoom),
        stored_reduce: stored.as_ref().is_some_and(|e| e.reduce),
        stored_skin: stored.as_ref().and_then(|e| e.skin).or(user_data::OWN_NAME.map(|_| Skin::Apple)).or(cfg!(target_os = "android").then_some(Skin::Glass)),
        mini: mini::MiniWindow::default(),
    };
    let options = Options {
        #[cfg(windows)]
        visible: !app.start_minimized,
        title: user_data::OWN_NAME.unwrap_or(tr("Rustify")).into(),
        app_id: APP_ID.into(),
        icon: Some(icons::chosen().picture(64)),
        #[cfg(target_os = "android")]
        size: (412., 892.),
        #[cfg(not(target_os = "android"))]
        size: (1340. * USUAL, 844. * USUAL),
        min_size: MIN_SIZE,
        ..Default::default()
    };
    #[cfg(target_os = "android")]
    rust_glass::android_crumb("run_app: opening the event loop window");
    #[cfg(target_os = "android")]
    let result = run_android(options, app, android);
    #[cfg(not(target_os = "android"))]
    let result = run(options, app);
    drop(entered);
    // Dropping the runtime would wait for a running file scan or an open folder dialog.
    rt.shutdown_timeout(Duration::from_millis(250));
    #[cfg(not(target_os = "android"))]
    drop(instance);
    result
}

fn report_startup_error(error: &str) {
    let dir = user_data::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("startup-error.log"), format!("{error}\n"));
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let body: Vec<u16> = format!("{}\n\n{error}", tr("Rustify couldn’t start:"))
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let title: Vec<u16> = tr("Rustify").encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(target_os = "android")]
    {
        log::error!("startup: Rustify couldn't start: {error}");
        rust_glass::android_crumb(&format!("startup error: {error}"));
        rust_glass::android_show_error(error);
    }
    #[cfg(all(not(windows), not(target_os = "android")))]
    eprintln!("Rustify couldn’t start: {error}");
}

#[test]
fn larger_monitors_get_a_larger_interface() {
    let at = |points: f32| (display_scale(points) * 100.).round() / 100.;
    assert_eq!([1080., 1440., 2160.].map(at), [1., 1.15, 1.41]);
    assert_eq!(at(768.), 1., "a small one keeps its points");
    assert_eq!(at(0.), 1., "and so does one of unknown size");
    assert_eq!(at(8640.), 1.5);
}

/// Starts the desktop application.
#[cfg(not(target_os = "android"))]
pub fn start() {
    native::tune_allocator();
    let _ = i18n::init_for_launch();
    if let Err(error) = run_app() {
        report_startup_error(&error);
    }
}

/// Called once from the Kotlin activity after it is created: proves that the native
/// methods of the app resolve, and leaves a mark in the startup trail.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_RustifyActivity_onNativeAttach(
    _env: *mut core::ffi::c_void,
    _this: *mut core::ffi::c_void,
) {
    rust_glass::android_attach_ok();
}

/// Called from the Kotlin activity when the system back gesture or button is pressed.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_RustifyActivity_onNativeBack(
    _env: *mut core::ffi::c_void,
    _this: *mut core::ffi::c_void,
) {
    rust_glass::android_system_back();
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_io_github_twinighted_rustifymobile_RustifyActivity_onNativeInsets(
    _env: *mut core::ffi::c_void,
    _this: *mut core::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    ime: i32,
) {
    rust_glass::android_set_insets(left, top, right, bottom, ime);
}

/// Makes every Rust panic visible under the logcat tag `Rustify` and appended to
/// `files/last-crash.txt` after the startup steps, so the trail shows where it stopped.
#[cfg(target_os = "android")]
fn install_panic_logger() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
        log::error!("RUST PANIC{place}: {info}");
        rust_glass::android_crash_block(&format!("RUST PANIC{place}: {info}\n"));
        previous(info);
    }));
}

/// Entry point of the Android NativeActivity. The system calls this on its own thread right
/// after the shared library is loaded.
///
/// Nothing in here may panic out of the function: when it returns or unwinds, android-activity
/// finishes the activity and the app closes. Every panic is caught, shown on the error screen
/// when possible, and then this thread waits, so the user can read the reason.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "Rust" fn android_main(app: rust_glass::winit::platform::android::activity::AndroidApp) {
    rust_glass::android_mark_start();
    // The activity handle is kept first, so the error screen works even for failures before
    // the event loop exists.
    rust_glass::android_set_app(&app);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_android_main(app)));
    let error = match outcome {
        Ok(Ok(())) => {
            rust_glass::android_crumb("event loop ended");
            log::info!("startup: event loop returned after {} ms", rust_glass::android_uptime_ms());
            return;
        }
        Ok(Err(error)) => error,
        Err(payload) => {
            let detail = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_owned());
            format!("Rustify stopped with an internal error. {detail}")
        }
    };
    // The report path gets its own guard: even a failing error screen must not close the app.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        report_startup_error(&error);
        rust_glass::android_crumb("startup failed; the error screen is up; waiting");
    }));
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// The startup work of [`android_main`]: environment, logging, language and the event loop.
/// Any panic or error here is caught by its caller and shown on the error screen.
#[cfg(target_os = "android")]
fn run_android_main(app: rust_glass::winit::platform::android::activity::AndroidApp) -> Result<(), String> {
    use std::path::PathBuf;
    let t = Instant::now();
    let files = app.internal_data_path().map(PathBuf::from);
    if let Some(files) = &files {
        std::env::set_var("RUSTIFY_DATA_DIR", files);
        let tmp = files.join("tmp");
        let _ = std::fs::create_dir_all(&tmp);
        std::env::set_var("TMPDIR", tmp);
    }
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("Rustify"),
    );
    let dir = files.as_ref().map_or_else(|| "unknown".to_owned(), |p| p.display().to_string());
    rust_glass::android_crumb(&format!("android_main entered; data dir {dir}"));
    log::info!("startup: data directory ready in {} ms", t.elapsed().as_millis());
    install_panic_logger();
    rust_glass::android_crumb("panic logger installed");
    native::tune_allocator();
    let lang_at = Instant::now();
    let _ = i18n::init_for_launch();
    rust_glass::android_crumb(&format!("language loaded in {} ms", lang_at.elapsed().as_millis()));
    rust_glass::android_crumb("entering event loop");
    run_app(app)
}

struct Desk {
    #[cfg(windows)]
    startup: Option<(Instant, autostart::Mode)>,
    #[cfg(windows)]
    setup_child: Option<std::process::Child>,
    dj: dj::PanelState,
    dj_access: Option<bool>,
    connect: connect::Receiver,
    media: Option<media::Media>,
    /// Cover URL already handed to the background prefetch for the lock-screen artwork.
    #[cfg(target_os = "android")]
    media_art: Option<String>,
    /// What the window title last said, so it only changes when the song does.
    window_title: String,
    hotkeys: Option<hotkeys::Hotkeys>,
    pace: pace::Pace,
    jobs: Jobs,
    rx: mpsc::Receiver<Event>,
    /// Events that arrived while nobody saw the window.
    waiting: VecDeque<Event>,
    player: Player,
    audio: Arc<PlayerState>,
    local: Arc<PlayerState>,
    prefs: Preferences,
    extra: Extras,
    downloads: OfflineManifest,
    download: Option<offline::ActiveDownload>,
    #[cfg(not(target_os = "android"))]
    presence: Option<discord::DiscordPresence>,
    route: Route,
    pages: Pages,
    loading: HashMap<Route, u64>,
    errors: HashMap<Route, &'static str>,
    serial: u64,
    likes: HashSet<String>,
    pending: Option<changes::Undo>,
    art: Art,
    movie: playback::Movie,
    mixer: mixer::Mixer,
    friends: friends::FriendsState,
    themes: themes::Themes,
    picture: picture::Picture,
    updater: updater::Updater,
    news: Option<updater::News>,
    v: View,
    look: Look,
    #[cfg(feature = "lab")]
    lab: lab::Lab,
}
