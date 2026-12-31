//! Phone interface for Rustify Mobile.
//!
//! This file holds the state, the frame loop, the bottom glass bar, the mini
//! player, the full player and the sign-in screen. `screens` draws the
//! browsable pages and `settings` draws the settings groups.
//! All of them work on the same [`Desk`] as the desktop window, so every
//! feature shares one implementation.

use super::*;
use rust_glass::context::{HostCommand, Insets};
use rust_glass::input::Key;
use rust_glass::prelude::*;

mod screens;
mod settings;

pub(super) const GREEN: u32 = 0x1ED760;

/// The custom CSS theme the phone is using (empty when custom CSS is off).
fn css_theme() -> crate::css::PhoneCss {
    crate::css::phone_css()
}

/// Accent colour from custom CSS, or the Spotify green.
pub(super) fn accent() -> Color {
    css_theme().accent.unwrap_or(Color::hex(GREEN))
}

pub(super) fn accent_rgb() -> u32 {
    let c = accent();
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (f(c.r) << 16) | (f(c.g) << 8) | f(c.b)
}

/// Ink colour that reads on an accent fill.
pub(super) fn accent_ink() -> Color {
    let c = accent();
    if 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b > 0.45 {
        Color::black(0.92)
    } else {
        Color::WHITE
    }
}

/// Top and bottom of an accent button fill, a little lighter or darker than `accent()`.
pub(super) fn accent_grad(held: bool) -> (Color, Color) {
    let c = accent();
    let (h, s, v) = c.to_hsv();
    if held {
        (Color::from_hsv(h, s, (v - 0.04).max(0.0)), Color::from_hsv(h, s, (v - 0.22).max(0.0)))
    } else {
        (Color::from_hsv(h, s, (v + 0.06).min(1.0)), Color::from_hsv(h, s, (v - 0.14).max(0.0)))
    }
}

/// Main text colour from custom CSS, or white.
pub(super) fn ink() -> Color {
    css_theme().text.unwrap_or(Color::WHITE)
}

/// Secondary text colour: CSS --muted lifted enough to stay readable, or white at `alpha`.
pub(super) fn muted(alpha: f32) -> Color {
    match css_theme().muted {
        Some(c) => c.alpha((alpha + (1.0 - alpha) * 0.45).clamp(0.6, 1.0)),
        None => Color::white(alpha),
    }
}

/// Corner for pill buttons: CSS --button-radius when set, else a full capsule.
pub(super) fn pill_corner() -> Corner {
    css_theme().button_radius.map_or(Corner::Capsule, |r| Corner::Radius(r.clamp(0.0, 64.0)))
}

/// Card and panel corner radius from custom CSS, or the given default.
pub(super) fn card_radius(default: f32) -> f32 {
    css_theme().radius.unwrap_or(default).clamp(0.0, 48.0)
}

/// Album art corner radius from custom CSS, or the given default.
pub(super) fn cover_radius(default: f32) -> f32 {
    let t = css_theme();
    t.cover_radius.or(t.radius).unwrap_or(default).clamp(0.0, 64.0)
}

// ----- state -----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    Home,
    Search,
    Library,
}

impl Tab {
    pub(super) const ALL: [Tab; 3] = [Tab::Home, Tab::Search, Tab::Library];
    pub(super) fn index(self) -> usize {
        match self {
            Tab::Home => 0,
            Tab::Search => 1,
            Tab::Library => 2,
        }
    }
    fn icon(self) -> Icon {
        match self {
            Tab::Home => Icon::Home,
            Tab::Search => Icon::Search,
            Tab::Library => Icon::Library,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Search => "Search",
            Tab::Library => "Library",
        }
    }
}

/// A place above the tab root. Model routes behave like on the desktop; the
/// rest are phone-only pages that still drive the same `Desk` data.
#[derive(Clone, PartialEq)]
pub(super) enum Dest {
    Route(Route),
    Downloads,
    Connect,
    PickPinned,
    Css,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SheetTab {
    Lyrics,
    Queue,
    Dj,
    Timer,
}

impl SheetTab {
    const ALL: [SheetTab; 4] = [SheetTab::Lyrics, SheetTab::Queue, SheetTab::Dj, SheetTab::Timer];
    fn label(self) -> &'static str {
        match self {
            SheetTab::Lyrics => "Lyrics",
            SheetTab::Queue => "Queue",
            SheetTab::Dj => "DJ",
            SheetTab::Timer => "Timer",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Group {
    Playback,
    Glass,
    Shortcut,
    Performance,
    TabBar,
    Audio,
}

impl Group {
    pub(super) const ALL: [Group; 6] = [
        Group::Playback,
        Group::Glass,
        Group::Shortcut,
        Group::Performance,
        Group::TabBar,
        Group::Audio,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Group::Playback => "Playback and look",
            Group::Glass => "Glass bar",
            Group::Shortcut => "Playlist shortcut",
            Group::Performance => "Performance",
            Group::TabBar => "Tab bar",
            Group::Audio => "Audio",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Group::Playback => Icon::Palette,
            Group::Glass => Icon::Sparkles,
            Group::Shortcut => Icon::Pin,
            Group::Performance => Icon::Sliders,
            Group::TabBar => Icon::Grid,
            Group::Audio => Icon::Volume,
        }
    }
}

pub(super) enum LoginAction {
    None,
    SignIn,
    Retry,
    Cancel,
    ApplyProxy,
}

/// The small copy of the glass switches that drawing needs every frame.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub reduce_blur: bool,
    pub no_blend: bool,
    pub reduce: bool,
}

impl Look {
    pub(super) fn of(e: &Extras) -> Self {
        Self {
            reduce_blur: e.reduce_blur,
            no_blend: e.no_blend,
            reduce: e.reduce,
        }
    }
}

/// Playback position smoothed between player snapshots.
#[derive(Default)]
pub(super) struct PosSync {
    uri: String,
    generation: u64,
    raw: u64,
    base: u64,
    at: f64,
    playing: bool,
}

pub(crate) struct Mobile {
    frames: u32,
    splash_t0: f64,
    splash_age: f32,
    splash_enabled: bool,
    pub(super) tab: Tab,
    pub(super) stack: Vec<Dest>,
    pub(super) pending_dest: Option<Dest>,
    pub(super) player_open: bool,
    pub(super) sheet: Option<SheetTab>,
    pub(super) group: Group,
    pub(super) query: String,
    /// The query whose results are on the Search tab, if any.
    pub(super) search_active: Option<String>,
    pub(super) query_draft: String,
    pub(super) lib_filter: u8,
    pub(super) pending_uri: Option<String>,
    // Tab bar gestures and animation.
    bar_down: bool,
    bar_started: f64,
    bar_x: f32,
    bar_from: f32,
    bar_drag: bool,
    bar_lift: f32,
    // Player.
    pub(super) seek_frac: Option<f32>,
    vol_last: f32,
    pos: PosSync,
    pulse_phase: f32,
    pl_down: bool,
    pl_start_y: f32,
    pl_drag: bool,
    pl_dy: f32,
    pub(super) dj_draft: String,
    // Phone-only pages.
    pub(super) css_draft: String,
    pub(super) css_loaded: bool,
    pub(super) css_reload: bool,
    pub(super) proxy_open: bool,
    // Service sync.
    media_key: Option<(String, bool, u64, u64, u64)>,
    asked_notifications: bool,
    desk_ready: bool,
    was_playing: bool,
    /// Key of the scroll view on screen, to reset its offset when it changes.
    pub(super) scroll_key: String,
}

impl Default for Mobile {
    fn default() -> Self {
        Self {
            frames: 0,
            splash_t0: 0.0,
            splash_age: 0.0,
            splash_enabled: true,
            tab: Tab::Home,
            stack: Vec::new(),
            pending_dest: None,
            player_open: false,
            sheet: None,
            group: Group::Playback,
            query: String::new(),
            search_active: None,
            query_draft: String::new(),
            lib_filter: 0,
            pending_uri: None,
            bar_down: false,
            bar_started: 0.0,
            bar_x: 0.0,
            bar_from: 0.0,
            bar_drag: false,
            bar_lift: 0.0,
            seek_frac: None,
            vol_last: 0.0,
            pos: PosSync::default(),
            pulse_phase: 0.0,
            pl_down: false,
            pl_start_y: 0.0,
            pl_drag: false,
            pl_dy: 0.0,
            dj_draft: String::new(),
            css_draft: String::new(),
            css_loaded: false,
            css_reload: false,
            proxy_open: false,
            media_key: None,
            asked_notifications: false,
            desk_ready: false,
            was_playing: false,
            scroll_key: String::new(),
        }
    }
}

// ----- platform hooks -----

#[cfg(target_os = "android")]
fn platform_media_update(playing: bool, title: &str, artist: &str, art: &str, dur: u64, pos: u64) -> bool {
    crate::android::media_update(playing, title, artist, art, dur, pos)
}
#[cfg(not(target_os = "android"))]
fn platform_media_update(_playing: bool, _title: &str, _artist: &str, _art: &str, _dur: u64, _pos: u64) -> bool {
    true
}

#[cfg(target_os = "android")]
fn platform_media_stop() {
    crate::android::media_stop();
}
#[cfg(not(target_os = "android"))]
fn platform_media_stop() {}

#[cfg(target_os = "android")]
fn platform_ask_notifications() {
    crate::android::request_notifications();
}
#[cfg(not(target_os = "android"))]
fn platform_ask_notifications() {}

pub(super) fn device_label() -> &'static str {
    static LABEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LABEL.get_or_init(|| {
        #[cfg(target_os = "android")]
        {
            let name = crate::android::device_name();
            if !name.is_empty() {
                return name;
            }
        }
        "This phone".to_owned()
    })
}

// ----- frame loop -----

impl Rustify {
    pub(crate) fn update_mobile(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        ctx.text.set_locale("en-US");
        if self.mobile.frames == 0 {
            self.mobile.splash_t0 = ctx.time;
        }
        self.mobile.frames = self.mobile.frames.saturating_add(1);
        self.mobile.splash_age = (ctx.time - self.mobile.splash_t0).max(0.0) as f32;
        #[cfg(target_os = "android")]
        if self.desk.is_some() {
            self.mobile_media_actions();
        }
        self.poll_auth();
        if let Some(uri) = rust_glass::take_uri() {
            self.mobile.pending_uri = Some(uri);
        }
        let back = std::mem::take(&mut ctx.input.back);
        self.css.set_enabled(self.desk.as_ref().is_some_and(|d| d.extra.custom_css));
        if std::mem::take(&mut self.mobile.css_reload) {
            self.css.reload();
        }
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);

        if let Some(d) = self.desk.as_ref() {
            ctx.theme.reduce_motion = d.extra.reduce;
        }
        if self.desk.is_some() {
            let Rustify { desk, mobile, proxy, .. } = self;
            let d = desk.as_mut().unwrap();
            if !mobile.desk_ready {
                mobile.desk_ready = true;
                mobile.vol_last = d.audio.volume;
            }
            let handled_back = before(ctx, mobile, d, back);
            let _ = handled_back;
            d.tick(ctx);
            let delay = draw(ctx, mobile, d, proxy);
            after(ctx, mobile, d, delay);
        } else {
            let action = draw_login(ctx, &self.auth, &mut self.proxy);
            match action {
                LoginAction::SignIn => self.connect(true),
                LoginAction::Retry => {
                    if self.auth_device || login::load_stored_session().is_none() {
                        self.connect(true)
                    } else {
                        self.connect(false)
                    }
                }
                LoginAction::Cancel => {
                    if let Some(task) = self.task.take() {
                        task.abort()
                    }
                    self.rx = mpsc::channel().1;
                    self.auth = Auth::Start(tr("Sign in when you’re ready."));
                }
                LoginAction::ApplyProxy => {
                    if !(signed_out().exists() && matches!(self.auth, Auth::Start(_))) {
                        self.connect(self.auth_device && login::load_stored_session().is_none())
                    }
                }
                LoginAction::None => {}
            }
            if matches!(self.auth, Auth::Waiting { .. } | Auth::Checking) {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            if back {
                if self.proxy.is_some() {
                    self.proxy = None;
                    ctx.set_focus(None);
                    ctx.request_repaint();
                } else {
                    rust_glass::move_to_back();
                }
            }
        }
        if self.desk.as_ref().is_some_and(|d| d.v.logout) {
            let mut signed_out = false;
            if let Some(d) = self.desk.as_mut() {
                if std::fs::write(super::signed_out(), b"").is_ok() && super::login::logout().is_ok() {
                    self.stored_zoom = d.extra.zoom;
                    self.stored_reduce = d.extra.reduce;
                    self.stored_skin = d.extra.skin;
                    d.extra.local_recent.clear();
                    d.extra.hidden_recent.clear();
                    d.shutdown(ctx);
                    signed_out = true;
                } else {
                    d.v.logout = false;
                    let _ = std::fs::remove_file(super::signed_out());
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t sign out. Try again."));
                }
            }
            if signed_out {
                platform_media_stop();
                self.mobile.media_key = None;
                reset_login_look();
                self.desk = None;
                self.auth = Auth::Start(tr("Sign in to listen on this device."));
            }
        }
        if self.desk.as_ref().is_some_and(|d| d.v.reconnect) {
            if let Some(d) = self.desk.as_mut() {
                self.stored_zoom = d.extra.zoom;
                self.stored_reduce = d.extra.reduce;
                self.stored_skin = d.extra.skin;
                d.shutdown(ctx);
            }
            platform_media_stop();
            self.mobile.media_key = None;
            self.desk = None;
            self.proxy = None;
            self.mobile.proxy_open = false;
            self.auth = Auth::Start(tr("Connecting to Spotify…"));
            self.connect(false);
        }
    }

    pub(crate) fn mobile_setup(&mut self, ctx: &mut Context) {
        ctx.theme.dark = true;
        ctx.theme.accent = Color::hex(GREEN);
        ctx.theme.body_size = 15.;
        ctx.theme.scroll_bars = false;
        ctx.theme.quiet_scroll_bars = true;
        ctx.quality = Quality::Reduced;
        ctx.text.add_font(include_bytes!("../../../../assets/fonts/FredokaOne-Regular.ttf").to_vec());
        ctx.text.set_family("Fredoka One", false);
        ctx.text.set_locale("en-US");
        // Read the saved switches before the account session exists, so the
        // splash and the first frame already follow them.
        let stored: Option<Extras> = std::fs::read(user_data::data_dir().join("interface.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(e) = stored {
            // Reduce animation skips the 3 second intro and shows the logo at once.
            self.mobile.splash_enabled = e.gpu_splash && !e.reduce;
        }
        self.login_since = None;
        if !signed_out().exists() {
            self.connect(false)
        }
    }

    pub(crate) fn mobile_woken(&mut self, _ctx: &mut Context) {
        #[cfg(target_os = "android")]
        if self.desk.is_some() {
            self.mobile_media_actions();
        }
        let Rustify { desk, mobile, .. } = self;
        if let Some(d) = desk.as_mut() {
            // Acknowledge before reading the snapshot, so a change racing with
            // this pass wakes the host again.
            d.player.acknowledge_playback_change();
            let a = d.player.snapshot();
            d.local = a.clone();
            d.audio = a;
            d.mix_tick();
            // The player wakes the host when a song starts, ends or pauses, so
            // the notification, the sleep timer and the session stay right
            // without a background timer.
            d.sleep_poll(None);
            if d.v.sleep.is_some() && !d.audio.is_on() {
                d.clear_sleep(None);
            }
            if d.audio.is_playing() && d.audio.now_playing.is_some() {
                d.sync_discord();
            }
            media_sync(mobile, d);
        }
    }

    /// Runs in the background only while a sleep timer is armed. No drawing,
    /// no animation: only the sleep timer and the media notification. Without
    /// one, playback changes are handled on wake and no timer runs at all.
    pub(crate) fn mobile_minimized(&mut self) {
        #[cfg(target_os = "android")]
        if self.desk.is_some() {
            self.mobile_media_actions();
        }
        self.poll_auth();
        let Rustify { desk, mobile, .. } = self;
        if let Some(d) = desk.as_mut() {
            d.player.acknowledge_playback_change();
            let a = d.player.snapshot();
            d.local = a.clone();
            d.mix_tick();
            d.audio = a;
            d.sleep_poll(None);
            if d.v.sleep.is_some() && !d.audio.is_on() {
                d.clear_sleep(None);
            }
            if d.audio.is_playing() && d.audio.now_playing.is_some() {
                d.sync_discord();
            }
            media_sync(mobile, d);
        }
    }

    pub(crate) fn mobile_close(&mut self, _ctx: &mut Context) {
        self.mobile_shutdown();
    }

    /// Stops the playback service and saves state. Used when the activity is
    /// destroyed as well as by the regular close hook.
    pub(crate) fn mobile_shutdown(&mut self) {
        platform_media_stop();
        self.shutdown();
    }

    pub(crate) fn mobile_sleep(&mut self, ctx: &mut Context) {
        // Free the Canvas frames and the decoder while the screen is away.
        if let Some(d) = self.desk.as_mut() {
            d.mobile_canvas = false;
            d.movie.release_video(ctx);
            // Save the session once when the app goes away, never on a timer.
            d.save();
        }
        // No finger is on the glass while the screen is away.
        self.mobile.bar_down = false;
        self.mobile.bar_drag = false;
        self.mobile.seek_frac = None;
        self.mobile.pl_down = false;
        self.mobile.pl_drag = false;
        self.mobile.pl_dy = 0.0;
    }

    pub(crate) fn mobile_awake(&mut self, ctx: &mut Context) {
        ctx.request_repaint();
    }

    pub(crate) fn mobile_splash_enabled(&self) -> bool {
        self.mobile.splash_enabled
    }

    pub(crate) fn mobile_splash_ready(&self) -> bool {
        let m = &self.mobile;
        if m.frames < 3 || m.splash_age < 0.75 {
            return false;
        }
        match &self.desk {
            Some(d) => {
                let ready = d.pages.contains_key(&d.route) || d.errors.contains_key(&d.route) || d.route.is_local();
                ready || m.splash_age > 2.4
            }
            None => !matches!(self.auth, Auth::Checking) || m.splash_age > 1.6,
        }
    }

    pub(crate) fn mobile_splash_done(&mut self) {
        rust_glass::crumb("splash done");
    }
}

#[cfg(target_os = "android")]
impl Rustify {
    /// Buttons pressed on the notification, the lock screen or a headset.
    pub(crate) fn mobile_media_actions(&mut self) {
        // Nothing may be drained while the desk is still loading: a headset
        // press on the sign-in screen waits in the queue for later.
        if self.desk.is_none() {
            return;
        }
        let actions = crate::android::take_actions();
        if actions.is_empty() {
            return;
        }
        let Some(d) = self.desk.as_mut() else {
            return;
        };
        for action in actions {
            use crate::android::MediaAction as A;
            // The notification belongs to the phone's own player, so every
            // button on it drives the local player, never a Connect device.
            let a = d.player.snapshot();
            match action {
                A::Play => {
                    if !a.is_on() {
                        d.player.send(PlayerCommand::SetPaused(false));
                    }
                }
                A::Pause => {
                    if a.is_on() {
                        d.player.send(PlayerCommand::SetPaused(true));
                    }
                }
                A::Toggle => d.player.toggle_pause(),
                A::Next => d.player.send(PlayerCommand::Next),
                A::Previous => d.player.send(PlayerCommand::Previous),
                A::Stop => d.player.stop(),
                A::Seek(ms) => d.player.seek_ms(ms.max(0) as u64),
            }
        }
        d.local = d.player.snapshot();
    }
}

// ----- service sync -----

/// What the phone's media notification depends on: track, on state, track
/// start, seek serial and duration. `is_on` stays true while the next song
/// loads at a track boundary, so the service and wake lock hold across it.
/// A paused song keeps its notification so the lock screen and a headset can
/// resume it; a stopped or finished song removes it.
fn media_key(a: &PlayerState, remote: bool) -> Option<(String, bool, u64, u64, u64)> {
    // Another Connect device drives playback: the phone shows no local
    // notification, neither playing nor paused.
    if remote {
        return None;
    }
    let on = a.is_on();
    if !on && !a.paused {
        return None;
    }
    let t = a.now_playing.as_ref()?;
    let dur = if a.duration_ms > 0 { a.duration_ms } else { t.duration_ms };
    Some((t.uri.clone(), on, a.playback_generation, a.seek_serial, dur))
}

fn media_sync(m: &mut Mobile, d: &mut Desk) {
    // The notification and foreground service belong to the phone's own
    // player only. Music playing on another Connect device needs neither a
    // wake lock nor audio focus here.
    let remote = !d.v.connect_remote.is_empty();
    let Some(key) = media_key(&d.local, remote) else {
        if m.media_key.take().is_some() {
            platform_media_stop();
        }
        return;
    };
    let a = &d.local;
    let on = key.1;
    let t = a.now_playing.as_ref().expect("media_key has a track");
    let dur = key.4;
    if m.media_key.as_ref() == Some(&key) {
        return;
    }
    m.media_key = Some(key);
    let title = if t.title.is_empty() { "Unknown".to_owned() } else { t.title.clone() };
    let artist = if !t.artist_names.is_empty() {
        t.artist_names.clone()
    } else {
        t.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
    };
    let art = t.art.pick(512).or_else(|| t.art.best_url()).unwrap_or_default();
    if !platform_media_update(on, &title, &artist, &art, dur, a.position_ms) {
        // Android refused the service start (for example a background start
        // limit); forget the key so the next pass tries again.
        m.media_key = None;
        return;
    }
    if on && !m.asked_notifications {
        m.asked_notifications = true;
        platform_ask_notifications();
    }
}

// ----- text and glass helpers -----

pub(super) fn fill(ui: &mut Ui, r: Rect, corner: impl Into<Corner>, color: Color) {
    ui.painter().fill(r, corner, color);
}

pub(super) fn grad(ui: &mut Ui, r: Rect, corner: impl Into<Corner>, a: Color, b: Color, dir: Vec2) {
    ui.painter().gradient(r, corner, a, b, dir)
}

pub(super) fn stroke(ui: &mut Ui, r: Rect, corner: impl Into<Corner>, width: f32, color: Color) {
    ui.painter().stroke(r, corner, width, color);
}

pub(super) fn glow(ui: &mut Ui, r: Rect, corner: impl Into<Corner>, softness: f32, color: Color) {
    ui.painter().shadow(r, corner, softness, color);
}


pub(super) fn text_c(ui: &mut Ui, r: Rect, s: &str, size: f32, weight: Weight, color: Color) {
    let l = ui.layout_text(s, &TextStyle::new(size).weight(weight));
    let y = (r.center().y - l.size.y * 0.5).round();
    let x = (r.center().x - l.size.x * 0.5).round();
    ui.painter().text(vec2(x, y), &l, color);
}

/// Text starting at `x`, vertically centred on `cy`. Returns its width.
pub(super) fn text_l(ui: &mut Ui, x: f32, cy: f32, s: &str, size: f32, weight: Weight, color: Color) -> f32 {
    let l = ui.layout_text(s, &TextStyle::new(size).weight(weight));
    let w = l.size.x;
    let y = (cy - l.size.y * 0.5).round();
    ui.painter().text(vec2(x.round(), y), &l, color);
    w
}

/// Text ending at `xr`, vertically centred on `cy`. Returns its width.
pub(super) fn text_r(ui: &mut Ui, xr: f32, cy: f32, s: &str, size: f32, weight: Weight, color: Color) -> f32 {
    let l = ui.layout_text(s, &TextStyle::new(size).weight(weight));
    let w = l.size.x;
    let y = (cy - l.size.y * 0.5).round();
    ui.painter().text(vec2((xr - w).round(), y), &l, color);
    w
}

/// Text centred on a point.
pub(super) fn text_cx(ui: &mut Ui, cx: f32, cy: f32, s: &str, size: f32, weight: Weight, color: Color) {
    let l = ui.layout_text(s, &TextStyle::new(size).weight(weight));
    let pos = vec2((cx - l.size.x * 0.5).round(), (cy - l.size.y * 0.5).round());
    ui.painter().text(pos, &l, color);
}

/// Cuts a long label to `chars` characters with an ellipsis.
pub(super) fn fit(s: &str, chars: usize) -> String {
    let count = s.chars().count();
    if count <= chars {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub(super) fn mmss(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub(super) fn long_time(ms: u64) -> String {
    let mins = ms / 60000;
    if mins >= 60 {
        format!("{} hr {} min", mins / 60, mins % 60)
    } else {
        format!("{mins} min")
    }
}

pub(super) fn song_rgb(d: &Desk) -> u32 {
    d.audio
        .now_playing
        .as_ref()
        .and_then(|t| t.color)
        .unwrap_or(0x7b5cff)
}

pub(super) fn is_liked(d: &Desk, uri: &str) -> bool {
    d.likes.contains(uri) || d.saved(uri)
}

/// Glass material for the phone: rounder and with a brighter rim than the
/// preset, less blur when asked for, and no bending at all when blend effects
/// are off.
pub(super) fn glass_mat(look: Look, base: Material, tint: Option<Color>, _alpha: f32) -> Material {
    let mut m = base;
    m.blur = if look.reduce_blur {
        3.0
    } else if let Some(b) = css_theme().blur {
        b.clamp(0.0, 24.0)
    } else {
        m.blur.min(14.0)
    };
    if look.no_blend {
        m.refraction = 0.;
        m.outer_refraction = 0.;
        m.dispersion = 0.;
        m.corner_dispersion = 0.;
        m.light_spill = 0.;
        m.pinch = 0.;
    }
    m.rim = (m.rim * 1.3).max(0.55);
    m.rim_width = m.rim_width.max(1.4);
    m.inner_glow = m.inner_glow.max(0.35);
    if let Some(c) = tint {
        m = m.tinted(c);
    }
    m
}

/// Draws liquid glass with an opacity of its own. The material has no
/// opacity field: it lives on the glass shape.
pub(super) fn glass_at(ui: &mut Ui, id: Id, r: Rect, corner: impl Into<Corner>, mat: Material, alpha: f32) {
    let corner: Corner = corner.into();
    let alpha = alpha.clamp(0.05, 1.0);
    let mut g = Glass::new(r, corner, mat).opacity(alpha);
    let _ = ui.ctx.prepare_glass(id, &mut g, false);
    ui.painter().glass(&g);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PillKind {
    /// Clear glass over the background.
    Glass,
    /// Green accent: the main action of a screen.
    Accent,
    /// Quiet glass for small secondary actions.
    Quiet,
}

/// A wide glass pill button with a bright rim and a glow. Returns whether it
/// was clicked this frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn pill_button(
    ui: &mut Ui,
    id: Id,
    r: Rect,
    label: &str,
    icon: Option<Icon>,
    kind: PillKind,
    song: Option<u32>,
    look: Look,
) -> bool {
    let resp = ui.interact(id, r, Sense::Click);
    let tint = song.unwrap_or_else(accent_rgb);
    let held = resp.held || resp.pressed;
    match kind {
        PillKind::Accent => {
            let (a, b) = accent_grad(held);
            if held {
                glow(ui, r, pill_corner(), 22.0, accent().alpha(0.7));
            }
            grad(ui, r, pill_corner(), a, b, vec2(0., 1.));
            stroke(ui, r.shrink(0.6), pill_corner(), 1.4, Color::white(0.6));
            draw_label(ui, r, label, icon, 16.0, Weight::Bold, accent_ink());
        }
        PillKind::Glass | PillKind::Quiet => {
            let base = if matches!(kind, PillKind::Quiet) { Material::CLEAR } else { Material::REGULAR };
            let quiet = matches!(kind, PillKind::Quiet);
            let alpha = if quiet { 0.8 } else { 0.9 };
            let tint_c = Color::hex(tint).alpha(if quiet { 0.14 } else { 0.24 });
            let mat = glass_mat(look, base, Some(tint_c), alpha);
            glass_at(ui, ui.make_id(("pill", id)), r, pill_corner(), mat, alpha);
            if held {
                fill(ui, r, pill_corner(), Color::white(0.14));
            }
            stroke(ui, r.shrink(0.75), pill_corner(), 1.3, Color::white(if held { 0.62 } else { 0.38 }));
            draw_label(ui, r, label, icon, 15.5, Weight::Semibold, ink());
        }
    }
    resp.clicked()
}

fn draw_label(ui: &mut Ui, r: Rect, label: &str, icon: Option<Icon>, size: f32, weight: Weight, color: Color) {
    if label.is_empty() {
        if let Some(ic) = icon {
            ui.painter().icon(r.center(), (r.height() * 0.46).min(26.0), ic, color);
        }
        return;
    }
    let l = ui.layout_text(label, &TextStyle::new(size).weight(weight));
    let iw = if icon.is_some() { size + 8.0 } else { 0.0 };
    let total = l.size.x + iw;
    let x = r.center().x - total * 0.5;
    let cy = r.center().y;
    if let Some(ic) = icon {
        ui.painter().icon(vec2(x + size * 0.5, cy), size + 2.0, ic, color);
    }
    let y = (cy - l.size.y * 0.5).round();
    ui.painter().text(vec2((x + iw).round(), y), &l, color);
}

/// A round liquid-glass pill button with a glow and a bright rim. The accent
/// kind is the main action (play or pause): green glass with a song-colour glow.
#[allow(clippy::too_many_arguments)]
pub(super) fn round_glass_button(
    ui: &mut Ui,
    id: Id,
    center: Vec2,
    diameter: f32,
    icon: Icon,
    icon_size: f32,
    kind: PillKind,
    active: bool,
    song: u32,
    look: Look,
) -> bool {
    let r = Rect::from_center_size(center, vec2(diameter, diameter));
    let resp = ui.interact(id, r, Sense::Click);
    let held = resp.held || resp.pressed;
    match kind {
        PillKind::Accent => {
            let (a, b) = accent_grad(held);
            glow(ui, r.shrink(diameter * 0.06), Corner::Capsule, diameter * 0.3, accent().alpha(if held { 0.5 } else { 0.72 }));
            grad(ui, r, Corner::Capsule, a, b, vec2(0.0, 1.0));
            stroke(ui, r.shrink(1.0), Corner::Capsule, 2.0, Color::white(if held { 0.55 } else { 0.82 }));
            ui.painter().icon(center, icon_size, icon, accent_ink());
        }
        PillKind::Glass | PillKind::Quiet => {
            let quiet = matches!(kind, PillKind::Quiet);
            let base = if quiet { Material::CLEAR } else { Material::REGULAR };
            let tint = Color::hex(song).alpha(if active { 0.44 } else if quiet { 0.14 } else { 0.22 });
            let mat = glass_mat(look, base, Some(tint), 0.92);
            let glow_a = if active { 0.5 } else if held { 0.36 } else { 0.2 };
            glow(ui, r, Corner::Capsule, diameter * 0.16, Color::hex(song).alpha(glow_a));
            glass_at(ui, ui.make_id(("rbtn", id)), r, Corner::Capsule, mat, 0.92);
            if active {
                grad(ui, r, Corner::Capsule, Color::white(0.26), Color::hex(song).alpha(0.36), vec2(0.0, 1.0));
                glow(ui, r, Corner::Capsule, diameter * 0.14, Color::hex(song).alpha(0.45));
            }
            if held {
                fill(ui, r, Corner::Capsule, Color::white(0.14));
            }
            stroke(
                ui,
                r.shrink(0.9),
                Corner::Capsule,
                if active { 1.9 } else { 1.4 },
                Color::white(if active { 0.8 } else if held { 0.62 } else { 0.42 }),
            );
            ui.painter().icon(center, icon_size, icon, ink());
        }
    }
    resp.clicked()
}

/// A compact glass pill: an icon and a short label, for a row of four actions.
#[allow(clippy::too_many_arguments)]
pub(super) fn small_pill(
    ui: &mut Ui,
    id: Id,
    r: Rect,
    label: &str,
    icon: Option<Icon>,
    kind: PillKind,
    song: u32,
    look: Look,
) -> bool {
    let resp = ui.interact(id, r, Sense::Click);
    let held = resp.held || resp.pressed;
    match kind {
        PillKind::Accent => {
            let (a, b) = accent_grad(held);
            glow(ui, r, pill_corner(), 18.0, accent().alpha(if held { 0.5 } else { 0.66 }));
            grad(ui, r, pill_corner(), a, b, vec2(0.0, 1.0));
            stroke(ui, r.shrink(0.7), pill_corner(), 1.4, Color::white(if held { 0.5 } else { 0.72 }));
            draw_label(ui, r, label, icon, 13.0, Weight::Bold, accent_ink());
        }
        PillKind::Glass | PillKind::Quiet => {
            let quiet = matches!(kind, PillKind::Quiet);
            let base = if quiet { Material::CLEAR } else { Material::REGULAR };
            let alpha = if quiet { 0.8 } else { 0.9 };
            let tint = Color::hex(song).alpha(if quiet { 0.12 } else { 0.24 });
            let mat = glass_mat(look, base, Some(tint), alpha);
            glow(ui, r, pill_corner(), 12.0, Color::hex(song).alpha(if held { 0.34 } else { 0.16 }));
            glass_at(ui, ui.make_id(("spill", id)), r, pill_corner(), mat, alpha);
            if held {
                fill(ui, r, pill_corner(), Color::white(0.14));
            }
            stroke(ui, r.shrink(0.75), pill_corner(), 1.3, Color::white(if held { 0.62 } else { 0.4 }));
            draw_label(ui, r, label, icon, 13.0, Weight::Semibold, if quiet { muted(0.86) } else { ink() });
        }
    }
    resp.clicked()
}

/// A square or round icon button, optionally highlighted in the accent colour.
pub(super) fn icon_button(
    ui: &mut Ui,
    id: Id,
    r: Rect,
    icon: Icon,
    size: f32,
    active: bool,
    song: Option<u32>,
    look: Look,
) -> bool {
    let resp = ui.interact(id, r, Sense::Click);
    let held = resp.held || resp.pressed;
    let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song.unwrap_or_else(accent_rgb)).alpha(0.16)), 0.75);
    glass_at(ui, ui.make_id(("ibtn", id)), r, Corner::Capsule, mat, 0.75);
    if held {
        fill(ui, r, Corner::Capsule, Color::white(0.16));
    }
    stroke(ui, r.shrink(0.75), Corner::Capsule, 1.2, Color::white(if held { 0.6 } else { 0.3 }));
    let color = if active { accent() } else { ink() };
    ui.painter().icon(r.center(), size, icon, color);
    resp.clicked()
}


/// Choice chips in rows of three. Returns the index picked this frame.
pub(super) fn chips(ui: &mut Ui, look: Look, song: u32, key: &'static str, labels: &[&str], selected: usize) -> Option<usize> {
    let w = ui.available_width();
    let gap = 8.0;
    let n = labels.len();
    let rows = n.div_ceil(3).max(1);
    let cw = if n > 0 && n <= 3 { (w - gap * (n as f32 - 1.0)) / n as f32 } else { (w - gap * 2.0) / 3.0 };
    let mut out = None;
    for r in 0..rows {
        let row = ui.allocate_response(vec2(w, 42.0), Sense::Hover).rect;
        for k in 0..3 {
            let i = r * 3 + k;
            if i >= n {
                break;
            }
            let rr = rect(row.left() + (cw + gap) * k as f32, row.top(), cw, 40.0);
            let on = i == selected;
            let resp = ui.interact(ui.make_id((key, i)), rr, Sense::Click);
            if on {
                grad(ui, rr, Corner::Capsule, Color::white(0.32), Color::hex(song).alpha(0.45), vec2(0., 1.));
                stroke(ui, rr.shrink(0.6), Corner::Capsule, 1.3, Color::white(0.62));
                text_c(ui, rr, &fit(labels[i], 16), 13.0, Weight::Bold, ink());
            } else {
                let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.12)), 0.8);
                glass_at(ui, ui.make_id(("chip", key, i)), rr, Corner::Capsule, mat, 1.0);
                stroke(ui, rr.shrink(0.65), Corner::Capsule, 1.1, Color::white(0.3));
                text_c(ui, rr, &fit(labels[i], 16), 13.0, Weight::Medium, muted(0.82));
            }
            if resp.clicked() && !on {
                out = Some(i);
            }
        }
        ui.space(4.0);
    }
    out
}

// ----- frame pieces -----

fn bg_targets(d: &Desk) -> (Color, Color) {
    let e = &d.extra;
    let idle = !d.audio.is_playing();
    if e.amoled_idle && idle {
        return (Color::rgb(0.0, 0.0, 0.0), Color::rgb(0.0, 0.0, 0.0));
    }
    let (mut top, mut bottom) = match d.audio.now_playing.as_ref() {
        None => (Color::hex(0x141126), Color::hex(0x05040a)),
        Some(t) => {
            let base = t.color.unwrap_or(0x3b2a7a);
            let (h, s, _) = Color::hex(base).to_hsv();
            let s = s.max(0.38);
            (
                Color::from_hsv(h, (s * 0.74).min(0.86), 0.32),
                Color::from_hsv(h, (s * 0.55).min(0.70), 0.055),
            )
        }
    };
    // Custom CSS background colours replace the song colour when set.
    let css = css_theme();
    if let Some(c) = css.bg_top {
        top = c;
    }
    if let Some(c) = css.bg_bottom {
        bottom = c;
    }
    (top, bottom)
}

fn anim_color(ctx: &mut Context, key: &'static str, target: Color, tuning: Tuning) -> Color {
    let t = target.to_array();
    let r = ctx.animate(Id::new((key, 0u8)), t[0], tuning);
    let g = ctx.animate(Id::new((key, 1u8)), t[1], tuning);
    let b = ctx.animate(Id::new((key, 2u8)), t[2], tuning);
    Color::rgb(r, g, b)
}

fn sync_pos(m: &mut Mobile, d: &Desk, time: f64) {
    let a = &d.audio;
    let uri = a.now_playing.as_ref().map(|t| t.uri.as_str()).unwrap_or("");
    let p = &mut m.pos;
    if p.uri != uri || p.generation != a.playback_generation {
        p.uri = uri.to_owned();
        p.generation = a.playback_generation;
        p.raw = a.position_ms;
        p.base = a.position_ms;
        p.at = time;
        p.playing = a.is_playing();
    } else if p.raw != a.position_ms || p.playing != a.is_playing() {
        p.raw = a.position_ms;
        p.base = a.position_ms;
        p.at = time;
        p.playing = a.is_playing();
    }
}

fn current_ms(m: &Mobile, a: &PlayerState, time: f64) -> u64 {
    let p = &m.pos;
    let dur = a.duration_ms;
    let extra = if p.playing { ((time - p.at).max(0.0) * 1000.0) as u64 } else { 0 };
    let v = p.base.saturating_add(extra);
    if dur > 0 { v.min(dur) } else { v }
}

fn link_route(text: &str) -> Option<Route> {
    let trimmed = text.trim();
    if let Some(r) = Route::link(trimmed) {
        return Some(r);
    }
    // Shared text may hold a link inside a sentence.
    for word in trimmed.split_whitespace() {
        let w = word.trim_matches(|c: char| ",.;:!?()[]{}<>\"'".contains(c));
        if w.starts_with("https://open.spotify.com/") || w.starts_with("spotify:") {
            if let Some(r) = Route::link(w) {
                return Some(r);
            }
        }
    }
    None
}

fn root_route(m: &Mobile) -> Route {
    match m.tab {
        Tab::Home => Route::home(),
        Tab::Library => Route::library(),
        Tab::Search => match m.search_active.clone().filter(|q| !q.is_empty()) {
            Some(q) => Route::Search(q),
            None => Route::Search(String::new()),
        },
    }
}

pub(super) fn select_tab(ctx: &mut Context, m: &mut Mobile, d: &mut Desk, idx: usize) {
    let tab = Tab::ALL[idx.min(2)];
    m.stack.clear();
    m.pending_dest = None;
    m.player_open = false;
    m.sheet = None;
    m.tab = tab;
    match tab {
        Tab::Home => d.go(Route::home()),
        Tab::Library => d.go(Route::library()),
        Tab::Search => {
            if let Some(q) = m.search_active.clone().filter(|q| !q.is_empty()) {
                d.go(Route::Search(q));
            } else if !matches!(d.route, Route::Search(_)) {
                // The empty search page needs nothing from Spotify; it shows Last played.
                d.route = Route::Search(String::new());
            }
        }
    }
    ctx.request_repaint();
}

/// Handles system links and Back before the page is drawn.
fn before(ctx: &mut Context, m: &mut Mobile, d: &mut Desk, back: bool) -> bool {
    if let Some(uri) = m.pending_uri.take() {
        if let Some(r) = link_route(&uri) {
            m.pending_dest = Some(Dest::Route(r));
            m.player_open = false;
            m.sheet = None;
            ctx.request_repaint();
        }
    }
    if let Some(dest) = m.pending_dest.take() {
        push_dest(m, d, dest);
    }
    if !back {
        return false;
    }
    if m.proxy_open {
        m.proxy_open = false;
        ctx.request_repaint();
        return true;
    }
    if m.player_open {
        if m.sheet.is_some() {
            m.sheet = None;
        } else {
            m.player_open = false;
        }
    } else if let Some(dest) = m.stack.pop() {
        if matches!(dest, Dest::Route(_)) {
            let prev = match m.stack.last() {
                Some(Dest::Route(r)) => Some(r.clone()),
                Some(_) => None,
                None => Some(root_route(m)),
            };
            if let Some(r) = prev {
                if matches!(r, Route::Search(ref q) if q.is_empty()) {
                    d.route = r;
                } else {
                    d.go(r);
                }
            }
        }
    } else if matches!(m.tab, Tab::Search) && m.search_active.is_some() {
        m.search_active = None;
        m.query.clear();
        m.query_draft.clear();
        d.route = Route::Search(String::new());
    } else {
        rust_glass::move_to_back();
    }
    ctx.request_repaint();
    true
}

fn after(ctx: &mut Context, m: &mut Mobile, d: &mut Desk, delay: Option<u64>) {
    // A sleep timer is never armed while playback is paused or stopped;
    // loading the next song still counts as playing.
    if d.v.sleep.is_some() && !d.audio.is_on() {
        d.clear_sleep(None);
    }
    media_sync(m, d);
    // Write the session when playback pauses or stops, not on a timer while
    // it plays and not at a track boundary while the next song loads.
    if m.was_playing && !d.audio.is_on() {
        d.save();
    }
    m.was_playing = d.audio.is_playing();
    if let Some(ms) = delay {
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
    if d.audio.audio_loading || !d.loading.is_empty() {
        // A spinner is on screen: keep it turning.
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// The pulse only moves while a song plays. Paused, the screen is static: no
/// timer runs and no frame is drawn.
fn pulse_runs(d: &Desk) -> bool {
    d.extra.pulse_on && !d.extra.reduce && d.audio.is_playing()
}

fn draw(ctx: &mut Context, m: &mut Mobile, d: &mut Desk, proxy: &mut Option<proxy::Form>) -> Option<u64> {
    // A focused caret blinks only while music plays; paused, it holds still
    // and asks for no frame.
    ctx.blink_on = d.audio.is_playing();
    let screen = ctx.screen;
    let ins = ctx.insets;
    let (top_t, bot_t) = bg_targets(d);
    let bg_top = anim_color(ctx, "bg-top", top_t, Tuning::SMOOTH);
    let bg_bot = anim_color(ctx, "bg-bot", bot_t, Tuning::SMOOTH);
    if pulse_runs(d) && !ctx.theme.reduce_motion {
        let speed = d.extra.pulse_speed.max(20) as f32 / 100.0;
        m.pulse_phase = (m.pulse_phase + ctx.dt * 2.2 * speed).rem_euclid(std::f32::consts::TAU);
    }
    sync_pos(m, d, ctx.time);

    let playing = d.audio.is_playing();
    let full_player = m.player_open && d.audio.now_playing.is_some();
    if m.player_open && !full_player {
        m.player_open = false;
        m.sheet = None;
    }
    d.mobile_canvas = full_player && m.sheet.is_none();
    let canvas_busy = full_player && m.sheet.is_none() && d.extra.canvas && d.movie.busy();
    let busy = d.audio.audio_loading
        || !d.loading.is_empty()
        || d.download.is_some()
        || m.pending_uri.is_some()
        || !d.art.settled()
        || canvas_busy
        || d.dj.busy();
    let look = Look::of(&d.extra);
    let bar_alpha = d.extra.bar_alpha();
    let outline_alpha = d.extra.outline_alpha();
    let pulse_on = d.extra.pulse_on && !d.extra.reduce && d.extra.pulse_speed > 0;
    let pulse_rgb = d.extra.pulse_rgb(Some(song_rgb(d)));
    let pulse_bright = (d.extra.pulse_bright.max(20) as f32 / 100.0).clamp(0.2, 1.5);
    let show_labels = d.extra.tab_labels;
    let song = song_rgb(d);
    let pulse_phase = m.pulse_phase;

    // Bottom geometry, shared with the pointer handling of the bar.
    let bar_h = 64.0;
    let has_mini = !full_player && d.audio.now_playing.is_some();
    let mini_h = if has_mini { 62.0 } else { 0.0 };
    let bar_rect = rect(
        screen.left() + 16.0,
        screen.bottom() - ins.bottom - 12.0 - bar_h,
        screen.width() - 32.0,
        bar_h,
    );
    let mini_rect = rect(
        screen.left() + 16.0,
        bar_rect.top() - 8.0 - mini_h,
        screen.width() - 32.0,
        mini_h,
    );
    let content_top = ins.top + 8.0;
    let content_bottom = if full_player {
        screen.bottom() - ins.bottom - 8.0
    } else {
        (if has_mini { mini_rect.top() } else { bar_rect.top() }) - 10.0
    };

    // Tab bar hold and drag: the bubble follows the finger, holding lifts the glass.
    let mut bubble_target = m.tab.index() as f32;
    let mut lift_target = 0.0f32;
    if !full_player {
        let ptr = ctx.input.pointer;
        let down = ctx.input.down;
        if ctx.input.pressed {
            if let Some(p) = ptr {
                if bar_rect.contains(p) {
                    m.bar_down = true;
                    m.bar_started = ctx.time;
                    m.bar_x = p.x;
                    m.bar_from = m.tab.index() as f32;
                    m.bar_drag = false;
                }
            }
        }
        if m.bar_down {
            if let Some(p) = ptr {
                m.bar_x = p.x;
            }
            let tab_w = bar_rect.width() / 3.0;
            let start_x = bar_rect.left() + tab_w * (m.bar_from + 0.5);
            if (m.bar_x - start_x).abs() > 10.0 {
                m.bar_drag = true;
            }
            if (ctx.time - m.bar_started) > 0.08 || m.bar_drag {
                lift_target = 1.0;
            }
            let pos = (m.bar_x - bar_rect.left()) / tab_w - 0.5;
            bubble_target = if m.bar_drag { pos.clamp(-0.35, 2.35) } else { m.bar_from };
            if !down || ctx.input.released {
                let inside = ptr.is_some_and(|p| bar_rect.expand(6.0).contains(p));
                let idx = (((m.bar_x - bar_rect.left()) / tab_w).floor() as i32).clamp(0, 2) as usize;
                m.bar_down = false;
                let was_drag = m.bar_drag;
                m.bar_drag = false;
                if inside {
                    let target = if was_drag { idx } else { m.bar_from as usize };
                    if target != m.tab.index() || was_drag {
                        select_tab(ctx, m, d, target);
                    }
                    bubble_target = target as f32;
                } else {
                    bubble_target = m.tab.index() as f32;
                }
                lift_target = 0.0;
            }
        }
        m.bar_lift = ctx.animate(Id::new("bar-lift"), lift_target, Tuning::SMOOTH);
    } else {
        m.bar_lift = 0.0;
        if m.bar_down {
            m.bar_down = false;
            m.bar_drag = false;
        }
    }
    let bubble = ctx.animate(Id::new("tab-bubble"), bubble_target, if m.bar_down && m.bar_drag { Tuning::SNAP } else { Tuning::BOUNCY });
    let lift = m.bar_lift;
    let active_tab = if m.bar_down && m.bar_drag {
        (bubble.round().clamp(0.0, 2.0)) as usize
    } else {
        m.tab.index()
    };

    let mut delay: Option<u64> = if busy { Some(40) } else { None };
    if playing {
        let target = if full_player { 33 } else { 40 };
        delay = Some(delay.map_or(target, |v| v.min(target)));
    }
    if pulse_on && pulse_runs(d) && !ctx.theme.reduce_motion {
        delay = Some(delay.map_or(34, |v| v.min(34)));
    }
    if m.bar_down {
        delay = Some(16);
    }

    region(ctx, "mobile", screen, |ui| {
        grad(ui, screen, Corner::Radius(0.0), bg_top, bg_bot, vec2(0.0, 1.0));
        if let Some(g) = css_theme().bg_glow {
            glow(ui, rect(screen.left() + 24.0, screen.top() - 90.0, screen.width() - 48.0, 300.0), Corner::Capsule, 120.0, g);
        }
        if full_player {
            if let Some(a) = draw_player(ui, m, d, look, ins, content_bottom) {
                apply_player_action(m, d, a);
            }
            if let Some(dest) = m.pending_dest.take() {
                push_dest(m, d, dest);
            }
        } else {
            let page_rect = rect(screen.left(), content_top, screen.width(), (content_bottom - content_top).max(80.0));
            ui.in_rect("page", page_rect, |ui| {
                screens::page(ui, m, d, look);
            });
            if let Some(dest) = m.pending_dest.take() {
                push_dest(m, d, dest);
            }
            if has_mini {
                if let Some(a) = draw_mini(ui, m, d, look, mini_rect) {
                    apply_player_action(m, d, a);
                }
                if let Some(dest) = m.pending_dest.take() {
                    push_dest(m, d, dest);
                }
            }
            draw_bar(
                ui,
                bar_rect,
                bubble,
                lift,
                active_tab,
                song,
                bar_alpha,
                outline_alpha,
                pulse_on,
                pulse_rgb,
                pulse_bright,
                pulse_phase,
                show_labels,
                look,
                m.bar_down && m.bar_drag,
            );
        }
    });
    if m.proxy_open {
        let mut close = false;
        let mut applied = false;
        region(ctx, "proxy-overlay", screen, |ui| {
            fill(ui, screen, Corner::Radius(0.0), Color::black(0.72));
            let pw = (screen.width() - 56.0).min(400.0);
            let x = (screen.width() - pw) * 0.5;
            let panel = rect(x, ins.top + 150.0, pw, 380.0);
            let form = proxy.get_or_insert_with(proxy::Form::default);
            match proxy_panel(ui, form, panel, look) {
                ProxyPanel::Applied => {
                    applied = true;
                    close = true;
                }
                ProxyPanel::Cancelled => close = true,
                ProxyPanel::None => {}
            }
        });
        if close {
            m.proxy_open = false;
            if applied {
                *proxy = None;
                d.v.reconnect = true;
            }
        }
    }
    delay
}

/// Applies a control pressed in the mini player or the full player.
fn apply_player_action(m: &mut Mobile, d: &mut Desk, a: PlayerAction) {
    match a {
        PlayerAction::Open => {
            m.player_open = true;
            m.sheet = None;
            m.pl_down = false;
            m.pl_drag = false;
            m.pl_dy = 0.0;
        }
        PlayerAction::CloseSheet => m.sheet = None,
        PlayerAction::ClosePlayer => {
            m.player_open = false;
            m.sheet = None;
            m.pl_down = false;
            m.pl_drag = false;
            m.pl_dy = 0.0;
            let r = root_route(m);
            if !matches!(r, Route::Search(ref q) if q.is_empty()) {
                d.go(r);
            }
        }
        PlayerAction::Sheet(tab) => m.sheet = Some(tab),
        PlayerAction::Device => {
            m.player_open = false;
            m.sheet = None;
            let r = root_route(m);
            if !matches!(r, Route::Search(ref q) if q.is_empty()) {
                d.go(r);
            }
            m.pending_dest = Some(Dest::Connect);
        }
        PlayerAction::Volume(v) => d.set_volume_active(v),
    }
}

pub(super) enum PlayerAction {
    Open,
    ClosePlayer,
    CloseSheet,
    Sheet(SheetTab),
    Device,
    Volume(f32),
}

pub(super) fn push_dest(m: &mut Mobile, d: &mut Desk, dest: Dest) {
    match &dest {
        Dest::Route(r) => {
            if m.stack.last() != Some(&dest) {
                d.go(r.clone());
                m.stack.push(dest);
            }
        }
        _ => m.stack.push(dest),
    }
}

// ----- mini player -----

fn draw_mini(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, r: Rect) -> Option<PlayerAction> {
    let t = d.audio.now_playing.as_ref()?;
    let art = t.art.clone();
    let uri = t.uri.clone();
    let title = if t.title.is_empty() { "Unknown".to_owned() } else { t.title.clone() };
    let artist = if !t.artist_names.is_empty() {
        t.artist_names.clone()
    } else {
        t.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
    };
    let playing = d.audio.is_playing();
    let liked = is_liked(d, &uri);
    let song = t.color.unwrap_or(0x7b5cff);
    let dur = d.audio.duration_ms.max(t.duration_ms);
    let pos = if dur > 0 {
        (current_ms(m, &d.audio, ui.ctx.time).min(dur)) as f32 / dur as f32
    } else {
        0.0
    };

    let mut action: Option<PlayerAction> = None;
    let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(song).alpha(0.26)), 0.92);
    let mr = card_radius(28.0);
    glass_at(ui, ui.make_id("mini-glass"), r, Corner::Radius(mr), mat, 0.92);
    stroke(ui, r.shrink(0.75), Corner::Radius((mr - 0.5).max(1.0)), 1.2, Color::white(0.32));
    // Progress hairline along the bottom edge.
    let line = rect(r.left() + 66.0, r.bottom() - 9.0, r.width() - 66.0 - 58.0, 2.5);
    fill(ui, line, Corner::Capsule, Color::white(0.16));
    if pos > 0.0 {
        let fill_r = rect(line.left(), line.top(), line.width() * pos.clamp(0.0, 1.0), line.height());
        fill(ui, fill_r, Corner::Capsule, Color::white(0.92));
    }
    let art_r = rect(r.left() + 8.0, r.center().y - 23.0, 46.0, 46.0);
    d.cover(ui, art_r, &art, true, Icon::Music);
    stroke(ui, art_r, Corner::Radius(23.0), 1.2, Color::white(0.25));
    let cy = r.center().y - 2.0;
    let text_x = art_r.right() + 12.0;
    let room = (r.right() - 96.0 - text_x).max(40.0);
    let max_chars = ((room / 8.6) as usize).max(6);
    text_l(ui, text_x, cy - 9.0, &fit(&title, max_chars), 15.5, Weight::Semibold, ink());
    text_l(ui, text_x, cy + 10.0, &fit(&artist, max_chars + 3), 12.5, Weight::Regular, muted(0.68));

    // Like, then the round glass play button, both at the right.
    let pp_r = rect(r.right() - 50.0, r.center().y - 21.0, 42.0, 42.0);
    let like_r = rect(r.right() - 88.0, r.center().y - 16.0, 32.0, 32.0);
    if icon_button(ui, ui.make_id("mini-like"), like_r, if liked { Icon::Heart } else { Icon::HeartOutline }, 19.0, liked, Some(song), look) {
        let full = d.audio.now_playing.clone();
        if let Some(t) = &full {
            d.like(ui.ctx, t);
        }
    }
    if round_glass_button(ui, ui.make_id("mini-pp"), pp_r.center(), 42.0, if playing { Icon::Pause } else { Icon::Play }, 20.0, PillKind::Accent, playing, song, look) {
        d.toggle();
    }
    // Tapping the rest of the capsule opens the player.
    let tap = ui.interact(ui.make_id("mini-tap"), rect(r.left(), r.top(), (r.width() - 96.0).max(10.0), r.height()), Sense::Click);
    if tap.clicked() {
        action = Some(PlayerAction::Open);
    }
    action
}

// ----- bottom tab bar -----

#[allow(clippy::too_many_arguments)]
fn draw_bar(
    ui: &mut Ui,
    r: Rect,
    bubble: f32,
    lift: f32,
    active_tab: usize,
    song: u32,
    bar_alpha: f32,
    outline_alpha: f32,
    pulse_on: bool,
    pulse_rgb: u32,
    pulse_bright: f32,
    pulse_phase: f32,
    show_labels: bool,
    look: Look,
    dragging: bool,
) {
    let bar_rad = card_radius(32.0);
    let corner = Corner::Radius(bar_rad);
    // 1. Dynamic blur and stronger bend, only in the strip behind the bar and
    //    only while a finger holds or drags the bar.
    if lift > 0.01 && !look.reduce_blur && !look.no_blend && !look.reduce {
        ui.painter().blur(r.expand(2.0), corner.clone(), 16.0 * lift);
    }
    // 2. Song colour glow behind the glass, stronger while the pulse is high.
    let pulse_a = if pulse_on {
        let wave = 0.5 + 0.5 * pulse_phase.sin();
        (0.22 + 0.55 * wave) * pulse_bright
    } else {
        0.0
    };
    if pulse_a > 0.01 {
        glow(ui, r, corner.clone(), 12.0, Color::hex(pulse_rgb).alpha((0.45 * pulse_a).min(0.8)));
    }
    // 3. The one connected glass bar.
    let mut base = Material::REGULAR;
    base.refraction += 26.0 * lift;
    base.depth += 8.0 * lift;
    let mat = glass_mat(look, base, Some(Color::hex(song).alpha(0.22)), bar_alpha);
    glass_at(ui, ui.make_id("tab-bar"), r, corner.clone(), mat, bar_alpha);
    // 4. Outline pulse: a bright rim in the song colour that breathes.
    if pulse_on && pulse_a > 0.01 {
        let c = Color::hex(pulse_rgb);
        stroke(
            ui,
            r.expand(1.5 - 0.5 * lift),
            Corner::Radius((bar_rad + 1.5).min(48.0)),
            2.2,
            c.alpha(((0.35 + 0.6 * pulse_a.min(1.0)).min(1.0) * outline_alpha).max(0.05)),
        );
    }
    stroke(ui, r.shrink(0.75), Corner::Radius((bar_rad - 0.5).max(1.0)), 1.2, Color::white((0.26 + 0.3 * lift) * outline_alpha));

    // 5. Sliding highlight bubble.
    let tab_w = r.width() / 3.0;
    let bcx = r.left() + tab_w * (bubble + 0.5);
    let bw = tab_w - 12.0;
    let bh = r.height() - 14.0;
    let bubble_r = rect(bcx - bw * 0.5, r.center().y - bh * 0.5, bw, bh);
    let bcolor = Color::hex(song);
    glow(ui, bubble_r, Corner::Capsule, 18.0, bcolor.alpha(0.42 + 0.25 * lift));
    grad(
        ui,
        bubble_r,
        Corner::Capsule,
        Color::white(0.30 + 0.12 * lift),
        bcolor.alpha(0.34 + 0.16 * lift),
        vec2(0.0, 1.0),
    );
    stroke(ui, bubble_r.shrink(0.6), Corner::Capsule, 1.4, Color::white(0.62));

    // 6. Icons and labels.
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let cx = r.left() + tab_w * (i as f32 + 0.5);
        let active = i == active_tab;
        let fg = if active { ink() } else { Color::white(0.56) };
        if show_labels {
            ui.painter().icon(vec2(cx, r.center().y - 9.0), 23.0, tab.icon(), fg);
            text_cx(ui, cx, r.center().y + 15.0, tab.label(), 10.5, Weight::Semibold, fg);
        } else {
            ui.painter().icon(vec2(cx, r.center().y), 25.0, tab.icon(), fg);
        }
    }
    let _ = dragging;
}

// ----- full player -----

fn draw_player(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, ins: Insets, bottom: f32) -> Option<PlayerAction> {
    let screen = ui.ctx.screen;
    let time = ui.ctx.time;
    let Some(track) = d.audio.now_playing.clone() else {
        m.player_open = false;
        return None;
    };
    let mut action: Option<PlayerAction> = None;
    let sheet = m.sheet;
    let a = d.audio.clone();
    let song = track.color.unwrap_or(0x7b5cff);
    let pad = 22.0;
    let w = screen.width() - pad * 2.0;
    let cx = screen.center().x;
    let base_top = ins.top + 14.0;
    let base_header_bottom = base_top + 50.0;
    let art_size = w.min((bottom - base_header_bottom - 280.0).max(180.0)).min(420.0);

    // Swipe down to the mini player: a drag that starts on the art or the top centre.
    if sheet.is_none() {
        let drag_zone = rect(
            screen.left() + pad + 50.0,
            base_top,
            w - 100.0,
            (base_header_bottom - base_top) + 6.0 + art_size,
        );
        if ui.ctx.input.pressed {
            if let Some(p) = ui.ctx.input.pointer {
                if drag_zone.contains(p) {
                    m.pl_down = true;
                    m.pl_start_y = p.y;
                    m.pl_drag = false;
                    m.pl_dy = 0.0;
                }
            }
        }
        if m.pl_down {
            if let Some(p) = ui.ctx.input.pointer {
                let dy = (p.y - m.pl_start_y).max(0.0);
                if !m.pl_drag && dy > 10.0 {
                    m.pl_drag = true;
                }
                if m.pl_drag {
                    m.pl_dy = dy;
                }
            }
            if !ui.ctx.input.down || ui.ctx.input.released {
                m.pl_down = false;
                let close = m.pl_drag && m.pl_dy > 96.0;
                if close {
                    action = Some(PlayerAction::ClosePlayer);
                } else {
                    m.pl_drag = false;
                    m.pl_dy = 0.0;
                }
            }
        }
    } else {
        m.pl_down = false;
        m.pl_drag = false;
        m.pl_dy = 0.0;
    }
    let shift = if m.pl_drag { m.pl_dy } else { 0.0 };
    let top = base_top + shift;
    let header_bottom = base_header_bottom + shift;

    // Header row: close chevron, where it plays from, favourite.
    if icon_button(ui, ui.make_id("pl-close"), rect(pad, top, 44.0, 44.0), Icon::ChevronDown, 22.0, false, Some(song), look) {
        action = Some(if sheet.is_some() { PlayerAction::CloseSheet } else { PlayerAction::ClosePlayer });
    }
    let from = if a.context_label.is_empty() { "Your queue".to_owned() } else { a.context_label.clone() };
    text_cx(ui, cx, top + 13.0, "PLAYING FROM", 10.5, Weight::Semibold, muted(0.5));
    text_cx(ui, cx, top + 29.0, &fit(&from, 24), 13.5, Weight::Semibold, muted(0.86));
    let liked = is_liked(d, &track.uri);
    if icon_button(ui, ui.make_id("pl-like"), rect(screen.right() - pad - 44.0, top, 44.0, 44.0), if liked { Icon::Heart } else { Icon::HeartOutline }, 22.0, liked, Some(song), look) {
        d.like(ui.ctx, &track);
    }

    if let Some(tab) = sheet {
        let sheet_r = rect(screen.left(), header_bottom, screen.width(), (bottom - header_bottom).max(140.0));
        draw_sheet(ui, m, d, look, sheet_r, tab, &a, song, time, ins);
        return action;
    }

    // Big art over the song colour glow; Canvas video plays in its place when on.
    let art_r = rect(cx - art_size * 0.5, header_bottom + 6.0, art_size, art_size);
    let ar_rad = cover_radius(32.0);
    glow(ui, art_r, Corner::Radius(ar_rad), 48.0, Color::hex(song).alpha(0.62));
    let canvas_on = d.extra.canvas && !d.movie.frames.is_empty() && d.movie.uri == track.uri;
    if canvas_on {
        d.movie.draw(ui, art_r, ar_rad, a.is_playing());
        stroke(ui, art_r.shrink(0.75), Corner::Radius(ar_rad), 1.4, Color::white(0.3));
    } else {
        d.cover(ui, art_r, &track.art, false, Icon::Music);
        stroke(ui, art_r.shrink(0.75), Corner::Radius(ar_rad), 1.2, Color::white(0.22));
    }
    if m.pl_drag {
        // The art dims a little while it is pulled down to the mini player.
        let k = (m.pl_dy / 300.0).clamp(0.0, 1.0);
        fill(ui, art_r, Corner::Radius(ar_rad), Color::black(0.32 * k));
    }

    // Title and artist under the art.
    let title = if track.title.is_empty() { "Unknown".to_owned() } else { track.title.clone() };
    let artist = if !track.artist_names.is_empty() {
        track.artist_names.clone()
    } else {
        track.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
    };
    let max_chars = ((w / 11.5) as usize).max(10);
    text_l(ui, pad + 4.0, art_r.bottom() + 25.0, &fit(&title, max_chars), 24.0, Weight::Bold, ink());
    text_l(ui, pad + 4.0, art_r.bottom() + 50.0, &fit(&artist, max_chars + 6), 15.0, Weight::Medium, muted(0.76));

    // Progress: slim bar, drag anywhere on it to seek.
    let dur = a.duration_ms.max(track.duration_ms);
    let bar_y = art_r.bottom() + 74.0;
    let bar = rect(pad, bar_y, w, 5.0);
    let hit = rect(pad - 8.0, bar_y - 16.0, w + 16.0, 37.0);
    let resp = ui.interact(ui.make_id("pl-seek"), hit, Sense::Click);
    if resp.held {
        if let Some(p) = resp.pointer {
            m.seek_frac = Some(((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        }
    }
    if !ui.ctx.input.down {
        if let Some(frac) = m.seek_frac.take() {
            if dur > 0 {
                d.seek_active((frac as f64 * dur as f64) as u64);
            }
        }
    }
    let pos = if let Some(frac) = m.seek_frac {
        (frac as f64 * dur as f64) as u64
    } else {
        let now = current_ms(m, &a, time);
        if dur > 0 { now.min(dur) } else { now }
    };
    let frac = if dur > 0 { (pos as f32 / dur as f32).clamp(0.0, 1.0) } else { 0.0 };
    fill(ui, bar, Corner::Capsule, Color::white(0.22));
    if frac > 0.0 {
        let fr = rect(bar.left(), bar.top(), (bar.width() * frac).max(5.0), bar.height());
        grad(ui, fr, Corner::Capsule, Color::WHITE, Color::white(0.8), vec2(1.0, 0.0));
        let knob = vec2(fr.right(), bar.center().y);
        ui.painter().shadow(Rect::from_center_size(knob, vec2(14.0, 14.0)), Corner::Capsule, 8.0, Color::white(0.55));
        fill(ui, Rect::from_center_size(knob, vec2(11.0, 11.0)), Corner::Capsule, Color::WHITE);
    }
    let ty = bar_y + 22.0;
    text_l(ui, bar.left() + 2.0, ty, &mmss(pos), 12.5, Weight::Medium, muted(0.72));
    text_r(ui, bar.right() - 2.0, ty, &mmss(dur), 12.5, Weight::Medium, muted(0.72));

    // Transport: round liquid-glass pills with glow and bright rims.
    let ctl_y = ty + 56.0;
    let playing = a.is_playing();
    let side_off = (w * 0.28).clamp(96.0, 112.0);
    if round_glass_button(ui, ui.make_id("pl-shuffle"), vec2(pad + 24.0, ctl_y), 44.0, d.shuffle_look(a.shuffle).0, 19.0, PillKind::Glass, a.shuffle, song, look) {
        d.toggle_shuffle_active();
    }
    let repeat_icon = if a.repeat == RepeatMode::Track { Icon::RepeatOne } else { Icon::Repeat };
    if round_glass_button(ui, ui.make_id("pl-repeat"), vec2(screen.right() - pad - 24.0, ctl_y), 44.0, repeat_icon, 19.0, PillKind::Glass, a.repeat != RepeatMode::Off, song, look) {
        d.cycle_repeat_active();
    }
    if round_glass_button(ui, ui.make_id("pl-prev"), vec2(cx - side_off, ctl_y + 2.0), 60.0, Icon::SkipBack, 27.0, PillKind::Glass, false, song, look) {
        d.player.send(PlayerCommand::Previous);
    }
    if round_glass_button(ui, ui.make_id("pl-play"), vec2(cx, ctl_y), 80.0, if playing { Icon::Pause } else { Icon::Play }, 32.0, PillKind::Accent, false, song, look) {
        d.toggle();
    }
    if round_glass_button(ui, ui.make_id("pl-next"), vec2(cx + side_off, ctl_y + 2.0), 60.0, Icon::SkipForward, 27.0, PillKind::Glass, false, song, look) {
        d.player.send(PlayerCommand::Next);
    }

    // Action row: Lyrics, Canvas, Download, DJ.
    let row_y = ctl_y + 62.0;
    let gap = 8.0;
    let pw = (w - gap * 3.0) / 4.0;
    let row_h = 44.0;
    if small_pill(ui, ui.make_id("pl-lyrics"), rect(pad, row_y, pw, row_h), "Lyrics", Some(Icon::Lyrics), PillKind::Glass, song, look) {
        action = Some(PlayerAction::Sheet(SheetTab::Lyrics));
    }
    if small_pill(ui, ui.make_id("pl-canvas"), rect(pad + pw + gap, row_y, pw, row_h), "Canvas", Some(Icon::Video), if d.extra.canvas { PillKind::Accent } else { PillKind::Glass }, song, look) {
        d.extra.canvas = !d.extra.canvas;
        d.save();
        if d.extra.canvas && d.movie.available == Some(false) {
            let _ = ui.ctx.toast(Some(Icon::Info), "No Canvas video for this song.");
        }
        ui.ctx.request_repaint();
    }
    let kept = d.kept(&track.uri);
    let (dl_label, dl_icon) = match kept {
        offline::Kept::Yes => ("Saved".to_owned(), Icon::Check),
        offline::Kept::Loads(done, total) if total > 1 => (format!("{}%", done * 100 / total), Icon::Download),
        offline::Kept::Loads(_, _) => ("…".to_owned(), Icon::Download),
        offline::Kept::No => ("Download".to_owned(), Icon::Download),
    };
    let dl_kind = if matches!(kept, offline::Kept::Yes) {
        PillKind::Accent
    } else if matches!(kept, offline::Kept::No) && offline::can_download(&track) {
        PillKind::Glass
    } else {
        PillKind::Quiet
    };
    if small_pill(ui, ui.make_id("pl-download"), rect(pad + (pw + gap) * 2.0, row_y, pw, row_h), &dl_label, Some(dl_icon), dl_kind, song, look) {
        match kept {
            offline::Kept::Yes => d.remove_download(ui.ctx, &track.uri),
            offline::Kept::Loads(_, _) => d.cancel_download(ui.ctx, &track.uri),
            offline::Kept::No => {
                if offline::can_download(&track) {
                    d.start_track_download(ui.ctx, &track);
                } else {
                    let _ = ui.ctx.toast(Some(Icon::Info), "This song can't be saved for offline use.");
                }
            }
        }
    }
    if small_pill(ui, ui.make_id("pl-dj"), rect(pad + (pw + gap) * 3.0, row_y, pw, row_h), "DJ", Some(Icon::Sparkles), PillKind::Glass, song, look) {
        action = Some(PlayerAction::Sheet(SheetTab::Dj));
    }

    // Volume slider above the bottom row.
    let brow_y = (bottom - 44.0).max(row_y + row_h + 56.0);
    let vol_y = (brow_y - 30.0).max(row_y + row_h + 22.0).min(brow_y - 26.0);
    let vol = d.audio.volume.clamp(0.0, 1.0);
    ui.painter().icon(vec2(pad + 10.0, vol_y), 19.0, if vol <= 0.001 { Icon::VolumeX } else { Icon::Volume }, Color::white(0.72));
    let vbar = rect(pad + 30.0, vol_y - 2.5, w - 34.0, 5.0);
    let vhit = rect(vbar.left() - 8.0, vol_y - 18.0, vbar.width() + 16.0, 36.0);
    let vresp = ui.interact(ui.make_id("pl-vol"), vhit, Sense::Click);
    let mut shown = vol;
    // On the release frame the pointer is still the last touch position, so
    // the final value goes out from the finger and never snaps back to the
    // older snapshot volume.
    if vresp.held || vresp.released {
        if let Some(p) = vresp.pointer {
            let v = ((p.x - vbar.left()) / vbar.width()).clamp(0.0, 1.0);
            shown = v;
            let step = if vresp.released { 0.005 } else { 0.03 };
            if (v - m.vol_last).abs() >= step {
                m.vol_last = v;
                action = Some(PlayerAction::Volume(v));
            }
        }
    }
    fill(ui, vbar, Corner::Capsule, Color::white(0.2));
    if shown > 0.0 {
        let vr = rect(vbar.left(), vbar.top(), (vbar.width() * shown).max(5.0), vbar.height());
        fill(ui, vr, Corner::Capsule, Color::WHITE);
        fill(ui, Rect::from_center_size(vec2(vr.right(), vbar.center().y), vec2(11.0, 11.0)), Corner::Capsule, Color::WHITE);
    }

    // Queue and the device playing on, along the bottom.
    let q_w = (w * 0.36).max(96.0);
    if pill_button(ui, ui.make_id("pl-queue"), rect(pad, brow_y, q_w, 44.0), "Queue", Some(Icon::MusicQueue), PillKind::Glass, Some(song), look) {
        action = Some(PlayerAction::Sheet(SheetTab::Queue));
    }
    let dev_w = w - q_w - 8.0;
    let dev = device_label();
    if pill_button(ui, ui.make_id("pl-device"), rect(pad + q_w + 8.0, brow_y, dev_w, 44.0), &fit(dev, ((dev_w - 40.0) / 7.6).max(6.0) as usize), Some(Icon::Devices), PillKind::Quiet, Some(song), look) {
        action = Some(PlayerAction::Device);
    }
    action
}

// ----- sheet: lyrics, queue, timer -----

#[allow(clippy::too_many_arguments)]
fn draw_sheet(
    ui: &mut Ui,
    m: &mut Mobile,
    d: &mut Desk,
    look: Look,
    r: Rect,
    tab: SheetTab,
    a: &PlayerState,
    song: u32,
    time: f64,
    ins: Insets,
) {
    let sr = card_radius(32.0);
    let mat = glass_mat(look, Material::THICK, Some(Color::hex(song).alpha(0.28)), 0.95);
    glass_at(ui, ui.make_id("sheet-glass"), r, Corner::Radius(sr), mat, 0.95);
    stroke(ui, r.shrink(0.75), Corner::Radius((sr - 0.5).max(1.0)), 1.3, Color::white(0.3));

    // Tabs inside the sheet.
    let tabs_r = rect(r.left() + 16.0, r.top() + 14.0, r.width() - 32.0, 44.0);
    let tw = tabs_r.width() / SheetTab::ALL.len() as f32;
    let mut switch_to: Option<SheetTab> = None;
    for (i, t) in SheetTab::ALL.iter().enumerate() {
        let tr = rect(tabs_r.left() + tw * i as f32 + 4.0, tabs_r.top(), tw - 8.0, tabs_r.height());
        let active = *t == tab;
        let resp = ui.interact(ui.make_id(("sheet-tab", i)), tr, Sense::Click);
        if active {
            grad(ui, tr, Corner::Capsule, Color::white(0.30), Color::hex(song).alpha(0.42), vec2(0.0, 1.0));
            stroke(ui, tr.shrink(0.6), Corner::Capsule, 1.3, Color::white(0.6));
        }
        text_c(ui, tr, t.label(), 14.5, if active { Weight::Bold } else { Weight::Medium }, if active { ink() } else { muted(0.62) });
        if resp.clicked() && !active {
            switch_to = Some(*t);
        }
    }
    if let Some(t) = switch_to {
        m.sheet = Some(t);
    }

    let body = rect(
        r.left() + 16.0,
        tabs_r.bottom() + 8.0,
        r.width() - 32.0,
        (r.bottom() - tabs_r.bottom() - 8.0 - ins.bottom.min(24.0) - 8.0).max(80.0),
    );
    match tab {
        SheetTab::Lyrics => {
            let uri = a.now_playing.as_ref().map(|t| t.uri.clone()).unwrap_or_default();
            let lr = Route::Lyrics(uri);
            d.ensure(&lr);
            let page = d.pages.get(&lr).cloned();
            let err = d.errors.get(&lr).copied();
            let pos = current_ms(m, a, time);
            ui.in_rect("sheet-lyrics", body, |ui| match page.as_deref() {
                Some(Page::Lyrics(l)) => {
                    if l.lines.is_empty() {
                        text_cx(ui, body.center().x, body.top() + 40.0, "No lyrics for this song.", 15.0, Weight::Medium, muted(0.62));
                    } else {
                        let active = playback::active_line(l, pos);
                        ScrollArea::new().id("lyrics-scroll").show(ui, |ui| {
                            ui.space(6.0);
                            for (i, line) in l.lines.iter().enumerate() {
                                let is_on = active == Some(i);
                                let resp = ui.allocate_response(vec2(ui.available_width(), 46.0), Sense::Click);
                                let lr = resp.rect;
                                let s = if line.words.trim().is_empty() { "♪" } else { line.words.trim() };
                                if is_on {
                                    let l = ui.layout_text(&fit(s, 40), &TextStyle::new(21.0).weight(Weight::Bold));
                                    let x = (lr.left() + 6.0).round();
                                    let y = (lr.center().y - l.size.y * 0.5).round();
                                    ui.painter().text(vec2(x, y), &l, ink());
                                } else {
                                    let dim = if active.is_some_and(|a| a > i) { 0.36 } else { 0.58 };
                                    text_l(ui, lr.left() + 6.0, lr.center().y, &fit(s, 46), 16.5, Weight::Medium, Color::white(dim));
                                }
                                if resp.clicked() && l.sync_type != "UNSYNCED" {
                                    d.seek_active(line.start_ms);
                                }
                            }
                            ui.space(30.0);
                        });
                    }
                }
                Some(_) => {}
                None => {
                    if let Some(e) = err {
                        text_cx(ui, body.center().x, body.top() + 40.0, friendly(e), 14.0, Weight::Medium, muted(0.66));
                    } else {
                        text_cx(ui, body.center().x, body.top() + 40.0, "Loading lyrics…", 14.5, Weight::Medium, muted(0.66));
                    }
                }
            });
        }
        SheetTab::Queue => {
            // Pills: Shuffle, Repeat, Timer.
            let pills_y = body.top();
            let pw = (body.width() - 16.0) / 3.0;
            let shuffle_on = a.shuffle;
            let rep_label = match a.repeat {
                RepeatMode::Off => "Repeat: Off",
                RepeatMode::Context => "Repeat: All",
                RepeatMode::Track => "Repeat: One",
            };
            if pill_button(ui, ui.make_id("q-shuffle"), rect(body.left(), pills_y, pw, 42.0), "Shuffle", Some(d.shuffle_look(shuffle_on).0), if shuffle_on { PillKind::Accent } else { PillKind::Glass }, Some(song), look) {
                d.toggle_shuffle_active();
            }
            if pill_button(ui, ui.make_id("q-repeat"), rect(body.left() + pw + 8.0, pills_y, pw, 42.0), rep_label, Some(Icon::Repeat), if a.repeat != RepeatMode::Off { PillKind::Accent } else { PillKind::Glass }, Some(song), look) {
                d.cycle_repeat_active();
            }
            if pill_button(ui, ui.make_id("q-timer"), rect(body.left() + (pw + 8.0) * 2.0, pills_y, pw, 42.0), "Timer", Some(Icon::Clock), PillKind::Glass, Some(song), look) {
                m.sheet = Some(SheetTab::Timer);
            }
            let list_r = rect(body.left(), pills_y + 50.0, body.width(), (body.bottom() - pills_y - 50.0).max(60.0));
            let upcoming = d.queue_shown(ui.ctx);
            let autoplay = a.autoplay;
            let mut play_index: Option<usize> = None;
            ui.in_rect("q-list", list_r, |ui| {
                ScrollArea::new().id("queue-scroll").show(ui, |ui| {
                    text_l(ui, 2.0, 16.0, "Next up", 17.0, Weight::Bold, ink());
                    ui.space(26.0);
                    if upcoming.is_empty() {
                        text_l(ui, 2.0, 24.0, "Nothing is next.", 14.0, Weight::Medium, muted(0.62));
                        text_l(ui, 2.0, 46.0, if autoplay { "Autoplay will pick similar songs." } else { "Turn on autoplay in Audio settings." }, 13.0, Weight::Regular, muted(0.5));
                        ui.space(50.0);
                    }
                    for (i, item) in upcoming.iter().enumerate() {
                        let t = &item.track;
                        let art = t.art.clone();
                        let title = if t.title.is_empty() { "Unknown".to_owned() } else { t.title.clone() };
                        let artist = if !t.artist_names.is_empty() {
                            t.artist_names.clone()
                        } else {
                            t.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
                        };
                        let dur = t.duration_ms;
                        let resp = ui.allocate_response(vec2(ui.available_width(), 56.0), Sense::Click);
                        let rr = resp.rect;
                        if resp.held {
                            fill(ui, rr, Corner::Radius(14.0), Color::white(0.08));
                        }
                        let ar = rect(rr.left() + 2.0, rr.center().y - 21.0, 42.0, 42.0);
                        d.cover(ui, ar, &art, true, Icon::Music);
                        let max_chars = (((rr.width() - 110.0) / 8.0) as usize).max(6);
                        text_l(ui, ar.right() + 10.0, rr.center().y - 9.0, &fit(&title, max_chars), 14.5, Weight::Semibold, ink());
                        text_l(ui, ar.right() + 10.0, rr.center().y + 9.0, &fit(&artist, max_chars + 3), 12.0, Weight::Regular, muted(0.62));
                        text_r(ui, rr.right() - 4.0, rr.center().y, &mmss(dur), 12.0, Weight::Regular, muted(0.55));
                        if resp.clicked() {
                            play_index = Some(i);
                        }
                    }
                    ui.space(20.0);
                });
            });
            if let Some(i) = play_index {
                d.play_next_up(ui.ctx, i);
            }
        }
        SheetTab::Dj => {
            ui.in_rect("sheet-dj", body, |ui| {
                let ask_h = 50.0;
                let list = rect(body.left(), body.top(), body.width(), (body.height() - ask_h).max(60.0));
                ui.in_rect("dj-list", list, |ui| {
                    ScrollArea::new().id("dj-scroll").show(ui, |ui| {
                        let full_w = ui.available_width();
                        let (thinking, messages, speaking) = d.dj_phone_state();
                        text_l(ui, 4.0, 14.0, "Spotify DJ", 19.0, Weight::Bold, ink());
                        ui.space(24.0);
                        if speaking {
                            text_l(ui, 4.0, 12.0, "DJ is speaking.", 13.5, Weight::Semibold, Color::hex(0x19E68C));
                            ui.space(24.0);
                            let slot = ui.allocate_response(vec2(full_w, 44.0), Sense::Hover).rect;
                            if pill_button(ui, ui.make_id("dj-skip"), slot, "Skip speech", Some(Icon::SkipForward), PillKind::Glass, Some(song), look) {
                                d.dj_skip_speech(ui.ctx);
                            }
                            ui.space(8.0);
                        }
                        if messages.is_empty() && !thinking {
                            let l = ui.layout_text(
                                "Ask for a mood, an artist or a moment. DJ mixes the music and talks between songs.",
                                &TextStyle::new(13.5).weight(Weight::Regular).wrap(full_w - 8.0),
                            );
                            let row = ui.allocate_response(vec2(full_w, l.size.y + 6.0), Sense::Hover).rect;
                            ui.painter().text(vec2(row.left() + 4.0, row.top()), &l, muted(0.62));
                            ui.space(6.0);
                        }
                        for (who, text) in &messages {
                            let size = if *who == 2 { 12.5 } else { 14.0 };
                            let weight = if *who == 1 { Weight::Semibold } else { Weight::Medium };
                            let l = ui.layout_text(text, &TextStyle::new(size).weight(weight).wrap(full_w - 44.0));
                            let bw = (l.size.x + 26.0).min(full_w);
                            let bh = l.size.y + 16.0;
                            let row = ui.allocate_response(vec2(full_w, bh + 6.0), Sense::Hover).rect;
                            if *who == 2 {
                                ui.painter().text(
                                    vec2((row.center().x - l.size.x * 0.5).round(), row.top() + 3.0),
                                    &l,
                                    Color::white(0.6),
                                );
                            } else {
                                let bubble = if *who == 0 {
                                    rect(row.right() - bw, row.top() + 1.0, bw, bh)
                                } else {
                                    rect(row.left(), row.top() + 1.0, bw, bh)
                                };
                                let tint = if *who == 0 { Color::hex(song).alpha(0.34) } else { Color::hex(0x19E68C).alpha(0.24) };
                                let mat = glass_mat(look, Material::CLEAR, Some(tint), 0.86);
                                glass_at(ui, ui.make_id(("dj-msg", who, text.as_str())), bubble, Corner::Radius(17.0), mat, 0.86);
                                stroke(ui, bubble.shrink(0.7), Corner::Radius(16.5), 1.2, Color::white(0.34));
                                ui.painter().text(vec2(bubble.left() + 13.0, bubble.top() + 8.0), &l, ink());
                            }
                        }
                        if thinking {
                            let dots = ".".repeat(1 + ((time * 2.0) as usize % 3));
                            let row = ui.allocate_response(vec2(full_w, 28.0), Sense::Hover).rect;
                            text_l(ui, 4.0, row.center().y, &format!("DJ is thinking{dots}"), 14.0, Weight::Semibold, Color::hex(0x19E68C));
                        }
                        ui.space(10.0);
                        // Ideas: "Let DJ pick" and suggestions, wrapped into rows.
                        let ideas: Vec<String> = std::iter::once("Let DJ pick".to_owned())
                            .chain(Desk::dj_phone_ideas().iter().map(|x| (*x).to_owned()))
                            .collect();
                        let mut picked: Option<String> = None;
                        let mut i = 0usize;
                        while i < ideas.len() {
                            let mut widths: Vec<f32> = Vec::new();
                            let mut total = 0.0f32;
                            let mut j = i;
                            while j < ideas.len() {
                                let tw = ui.ctx.measure(&ideas[j], 12.5, Weight::Medium).x + 30.0;
                                let extra = if widths.is_empty() { tw } else { tw + 8.0 };
                                if !widths.is_empty() && total + extra > full_w {
                                    break;
                                }
                                total += extra;
                                widths.push(tw.min(full_w));
                                j += 1;
                            }
                            let row = ui.allocate_response(vec2(full_w, 40.0), Sense::Hover).rect;
                            let mut x = row.left();
                            for (k, ww) in widths.iter().enumerate() {
                                let idx = i + k;
                                let rr = rect(x, row.top(), *ww, 38.0);
                                let on = idx == 0;
                                let resp = ui.interact(ui.make_id(("dj-idea", idx)), rr, Sense::Click);
                                if on {
                                    let (a, b) = accent_grad(false);
                                    grad(ui, rr, Corner::Capsule, a, b, vec2(0., 1.));
                                    stroke(ui, rr.shrink(0.7), Corner::Capsule, 1.3, Color::white(0.7));
                                } else {
                                    let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.18)), 0.85);
                                    glass_at(ui, ui.make_id(("dj-idea-g", idx)), rr, Corner::Capsule, mat, 0.9);
                                    stroke(ui, rr.shrink(0.7), Corner::Capsule, 1.2, Color::white(0.34));
                                }
                                text_c(ui, rr, &fit(&ideas[idx], 34), 12.5, if on { Weight::Bold } else { Weight::Medium }, if on { accent_ink() } else { ink() });
                                if resp.clicked() {
                                    picked = if idx == 0 { Some(String::new()) } else { Some(ideas[idx].clone()) };
                                }
                                x += *ww + 8.0;
                            }
                            ui.space(4.0);
                            i = j;
                        }
                        if let Some(p) = picked {
                            d.dj_phone_ask(ui.ctx, if p.is_empty() { None } else { Some(p) });
                        }
                        ui.space(10.0);
                    });
                });
                // Ask box, fixed at the bottom of the sheet.
                ui.in_rect("dj-ask", rect(body.left(), body.bottom() - ask_h + 4.0, body.width(), 44.0), |ui| {
                    let full_w = ui.available_width();
                    let row = ui.allocate_response(vec2(full_w, 44.0), Sense::Hover).rect;
                    let field_r = rect(row.left(), row.top(), (full_w - 82.0).max(80.0), 44.0);
                    let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.2)), 0.88);
                    glass_at(ui, ui.make_id("dj-field"), field_r, Corner::Capsule, mat, 0.9);
                    stroke(ui, field_r.shrink(0.75), Corner::Capsule, 1.3, Color::white(0.38));
                    let resp = ui.in_rect(
                        "dj-edit",
                        rect(field_r.left() + 14.0, field_r.top() + 6.0, field_r.width() - 28.0, field_r.height() - 12.0),
                        |ui| ui.add(TextEdit::new(&mut m.dj_draft).bare().hint("Ask DJ for something…").width(field_r.width() - 30.0)),
                    );
                    let entered = resp.submitted;
                    if entered {
                        ui.ctx.input.take_key(Key::Enter);
                    }
                    let send = pill_button(ui, ui.make_id("dj-send"), rect(row.right() - 74.0, row.top(), 74.0, 44.0), "Send", None, PillKind::Accent, Some(song), look);
                    let text = m.dj_draft.trim().to_owned();
                    if (send || entered) && !text.is_empty() {
                        d.dj_phone_ask(ui.ctx, Some(text));
                        m.dj_draft.clear();
                        ui.ctx.set_focus(None);
                    }
                });
            });
        }
        SheetTab::Timer => {
            ui.in_rect("sheet-timer", body, |ui| {
                ScrollArea::new().id("timer-scroll").show(ui, |ui| {
                    let playing = a.is_playing();
                    let status = d.sleep_status();
                    text_l(ui, 4.0, 16.0, "Sleep timer", 19.0, Weight::Bold, ink());
                    ui.space(24.0);
                    if let Some(s) = &status {
                        text_l(ui, 4.0, 18.0, &format!("Stops in {s}"), 15.0, Weight::Semibold, accent());
                        ui.space(28.0);
                    } else {
                        text_l(ui, 4.0, 16.0, "Stops playback after the chosen time.", 13.5, Weight::Regular, muted(0.62));
                        ui.space(26.0);
                    }
                    if !playing {
                        text_l(ui, 4.0, 14.0, "Start a song first. The timer is never armed while paused.", 13.0, Weight::Medium, muted(0.64));
                        ui.space(28.0);
                    }
                    let full_w = ui.available_width();
                    ui.add_enabled(playing && status.is_none(), |ui| {
                        let mins = [5u64, 10, 15, 20, 30, 45, 60, 90];
                        let gap = 8.0;
                        let bw = (full_w - gap * 3.0) / 4.0;
                        for row in mins.chunks(4) {
                            ui.horizontal(|ui| {
                                for &min in row {
                                    let resp = ui.allocate_response(vec2(bw, 46.0), Sense::Click);
                                    let rr = resp.rect;
                                    let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.2)), 0.85);
                                    glass_at(ui, ui.make_id(("timer-min", min)), rr, Corner::Capsule, mat, 1.0);
                                    stroke(ui, rr.shrink(0.7), Corner::Capsule, 1.2, Color::white(0.36));
                                    text_c(ui, rr, &format!("{min} min"), 13.5, Weight::Semibold, ink());
                                    if resp.clicked() {
                                        d.set_sleep_minutes(ui.ctx, min);
                                    }
                                }
                            });
                            ui.space(gap);
                        }
                        let slot = ui.allocate_response(vec2(full_w, 48.0), Sense::Hover).rect;
                        if pill_button(ui, ui.make_id("timer-track"), slot, "End of this track", Some(Icon::Music), PillKind::Glass, Some(song), look) {
                            d.set_sleep_end_of_track(ui.ctx);
                        }
                        ui.space(8.0);
                    });
                    if status.is_some() && d.sleep_status().is_some() {
                        let slot = ui.allocate_response(vec2(full_w, 48.0), Sense::Hover).rect;
                        if pill_button(ui, ui.make_id("timer-off"), slot, "Turn timer off", Some(Icon::Close), PillKind::Quiet, Some(song), look) {
                            d.clear_sleep(Some(ui.ctx));
                        }
                        ui.space(8.0);
                    }
                    ui.space(24.0);
                });
            });
        }
    }
}

/// What the proxy panel did this frame.
#[derive(Clone, Copy)]
enum ProxyPanel {
    None,
    Applied,
    Cancelled,
}

/// One proxy form panel, shared by the sign-in screen and the panel over the
/// app. Draws the glass card, the mode, the fields and the two pills.
fn proxy_panel(ui: &mut Ui, form: &mut proxy::Form, panel: Rect, look: Look) -> ProxyPanel {
    let mat = glass_mat(look, Material::THICK, None, 0.96);
    let pr = card_radius(28.0);
    glass_at(ui, ui.make_id("proxy-panel"), panel, Corner::Radius(pr), mat, 1.0);
    stroke(ui, panel.shrink(0.8), Corner::Radius((pr - 0.5).max(1.0)), 1.2, Color::white(0.34));
    text_l(ui, panel.left() + 18.0, panel.top() + 28.0, "Proxy settings", 20.0, Weight::Bold, ink());
    form.mode(ui, rect(panel.left() + 18.0, panel.top() + 52.0, panel.width() - 36.0, 38.0));
    ui.in_rect(
        "proxy-fields",
        rect(panel.left() + 18.0, panel.top() + 102.0, panel.width() - 36.0, 140.0),
        |ui| form.fields(ui),
    );
    let apply_r = rect(panel.left() + 18.0, panel.top() + panel.height() - 124.0, panel.width() - 36.0, 48.0);
    let ready = form.ready();
    let applied = ui.add_enabled(ready, |ui| {
        pill_button(ui, ui.make_id("proxy-apply"), apply_r, "Apply and reconnect", None, PillKind::Accent, None, look)
    }) && form.apply(ui.ctx);
    if applied {
        return ProxyPanel::Applied;
    }
    let cancel_r = rect(panel.left() + 18.0, panel.top() + panel.height() - 70.0, panel.width() - 36.0, 42.0);
    if pill_button(ui, ui.make_id("proxy-cancel"), cancel_r, "Cancel", None, PillKind::Quiet, None, look) {
        return ProxyPanel::Cancelled;
    }
    ProxyPanel::None
}

// ----- sign-in screen -----

/// The saved interface switches (reduce motion, blur, blend) for the sign-in
/// screen, read once before a desk exists.
static LOGIN_SAVED: std::sync::Mutex<Option<Look>> = std::sync::Mutex::new(None);

fn login_look() -> Look {
    let mut slot = LOGIN_SAVED.lock().unwrap_or_else(|e| e.into_inner());
    *slot.get_or_insert_with(|| Look::of(&crate::session::read_saved_extras()))
}

/// The next sign-in screen reads the saved switches again.
fn reset_login_look() {
    if let Ok(mut slot) = LOGIN_SAVED.lock() {
        *slot = None;
    }
}

fn draw_login(ctx: &mut Context, auth: &Auth, proxy: &mut Option<proxy::Form>) -> LoginAction {
    // Nothing animates on the sign-in screen when it is still, so a focused
    // caret does not blink there either.
    ctx.blink_on = false;
    let screen = ctx.screen;
    let ins = ctx.insets;
    let mut action = LoginAction::None;
    let w = (screen.width() - 56.0).min(400.0);
    let x = (screen.width() - w) * 0.5;
    let cx = screen.center().x;
    let look = login_look();

    region(ctx, "login", screen, |ui| {
        let css = css_theme();
        grad(ui, screen, Corner::Radius(0.0), css.bg_top.unwrap_or(Color::hex(0x1b1338)), css.bg_bottom.unwrap_or(Color::hex(0x05040b)), vec2(0.0, 1.0));
        glow(ui, rect(cx - 180.0, ins.top + 30.0, 360.0, 300.0), Corner::Capsule, 110.0, Color::hex(GREEN).alpha(0.16));
        // Mark: green disc with three black waves.
        let cy0 = ins.top + 150.0;
        let disc = Rect::from_center_size(vec2(cx, cy0), vec2(96.0, 96.0));
        glow(ui, disc, Corner::Capsule, 30.0, Color::hex(GREEN).alpha(0.5));
        fill(ui, disc, Corner::Capsule, Color::hex(GREEN));
        // Three curved black waves, the same official mark as the icon and splash.
        let waves: [(f32, f32, f32); 3] = [(42.0, 8.6, -2.0), (32.0, 7.6, 8.0), (22.0, 6.6, 18.0)];
        let half = 0.95_f32;
        for (radius, thick, dy) in waves {
            let center = vec2(cx, cy0 + 22.0 + dy);
            let wave = Color::hex(0x050505);
            ui.painter().arc(
                center,
                radius,
                thick,
                -std::f32::consts::FRAC_PI_2 - half,
                half * 2.0,
                wave,
                wave,
            );
        }
        text_cx(ui, cx, cy0 + 78.0, "Rustify", 42.0, Weight::Bold, ink());
        text_cx(ui, cx, cy0 + 110.0, "Spotify in liquid glass", 14.0, Weight::Medium, muted(0.62));
        let y = cy0 + 160.0;

        if proxy.is_none() {
            match auth {
                Auth::Checking => {
                    text_cx(ui, cx, y, "Connecting to Spotify…", 17.0, Weight::Semibold, Color::white(0.9));
                    let dots = 1 + ((ui.ctx.time * 2.0) as usize % 3);
                    text_cx(ui, cx, y + 30.0, &".".repeat(dots), 22.0, Weight::Bold, accent());
                }
                Auth::Waiting { code, url, base, end } => {
                    text_cx(ui, cx, y, "Connect Spotify", 24.0, Weight::Bold, ink());
                    text_cx(ui, cx, y + 30.0, "Enter this code on the pairing page.", 13.5, Weight::Regular, muted(0.66));
                    let box_r = rect(x, y + 52.0, w, 86.0);
                    let mat = glass_mat(look, Material::REGULAR, Some(accent().alpha(0.22)), 0.9);
                    let br = card_radius(26.0);
                    glass_at(ui, ui.make_id("login-code"), box_r, Corner::Radius(br), mat, 1.0);
                    stroke(ui, box_r.shrink(0.8), Corner::Radius((br - 0.5).max(1.0)), 1.2, Color::white(0.34));
                    text_cx(ui, cx, box_r.center().y, code, 38.0, Weight::Bold, accent());
                    text_cx(ui, cx, box_r.bottom() + 22.0, base, 12.5, Weight::Medium, muted(0.58));
                    let open_r = rect(x, box_r.bottom() + 46.0, w, 54.0);
                    if pill_button(ui, ui.make_id("login-open"), open_r, "Open in browser", Some(Icon::Link), PillKind::Accent, None, look) {
                        if url.starts_with("https://") {
                            ui.ctx.host_commands.push(HostCommand::OpenUrl(url.clone()));
                        }
                    }
                    let secs = end.saturating_duration_since(Instant::now()).as_secs();
                    text_cx(
                        ui,
                        cx,
                        open_r.bottom() + 30.0,
                        &format!("Waiting for approval · {}:{:02}", secs / 60, secs % 60),
                        13.5,
                        Weight::Medium,
                        Color::white(0.62),
                    );
                    let cancel_r = rect(x, open_r.bottom() + 56.0, w, 48.0);
                    if pill_button(ui, ui.make_id("login-cancel"), cancel_r, "Cancel", None, PillKind::Quiet, None, look) {
                        action = LoginAction::Cancel;
                    }
                }
                other => {
                    let msg = match other {
                        Auth::Start(s) => *s,
                        _ => "Connect your Spotify account to get started.",
                    };
                    text_cx(ui, cx, y, "Welcome", 26.0, Weight::Bold, ink());
                    let l = ui.layout_text(msg, &TextStyle::new(14.0).wrap(w));
                    let py = y + 28.0;
                    ui.painter().text(vec2((cx - l.size.x * 0.5).round(), py), &l, muted(0.7));
                    let sign_r = rect(x, py + l.size.y + 22.0, w, 56.0);
                    if pill_button(ui, ui.make_id("login-signin"), sign_r, "Sign in with Spotify", Some(Icon::Play), PillKind::Accent, None, look) {
                        action = LoginAction::SignIn;
                    }
                    let mut next_y = sign_r.bottom() + 12.0;
                    if !signed_out().exists() {
                        let retry_r = rect(x, next_y, w, 46.0);
                        if pill_button(ui, ui.make_id("login-retry"), retry_r, "Retry saved login", None, PillKind::Glass, None, look) {
                            action = LoginAction::Retry;
                        }
                        next_y = retry_r.bottom() + 10.0;
                    }
                    let proxy_r = rect(x, next_y, w, 44.0);
                    if pill_button(ui, ui.make_id("login-proxy"), proxy_r, "Proxy settings", Some(Icon::Sliders), PillKind::Quiet, None, look) {
                        *proxy = Some(proxy::Form::default());
                    }
                }
            }
        }
        if let Some(form) = proxy.as_mut() {
            fill(ui, screen, Corner::Radius(0.0), Color::black(0.72));
            let panel = rect(x, ins.top + 240.0, w, 366.0);
            let result = proxy_panel(ui, form, panel, look);
            match result {
                ProxyPanel::Applied => {
                    *proxy = None;
                    action = LoginAction::ApplyProxy;
                }
                ProxyPanel::Cancelled => *proxy = None,
                ProxyPanel::None => {}
            }
        }
        text_cx(ui, cx, screen.bottom() - ins.bottom - 18.0, "Version 0.2.6 · English", 11.5, Weight::Medium, Color::white(0.35));
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_key_follows_local_state_boundaries_and_seeks() {
        let mut a = PlayerState::default();
        assert_eq!(media_key(&a, false), None);
        a.now_playing = Some(Track { uri: "spotify:track:x".to_owned(), ..Track::default() });
        a.playing = true;
        let playing = media_key(&a, false).expect("playing track has a key");
        assert!(playing.1);
        // Another Connect device drives playback: no local notification.
        assert_eq!(media_key(&a, true), None);
        // Pausing keeps the notification (paused session) so it can resume.
        a.playing = false;
        assert_eq!(media_key(&a, false), None);
        a.paused = true;
        let paused = media_key(&a, false).expect("paused song keeps its notification");
        assert!(!paused.1);
        assert_eq!(media_key(&a, true), None, "remote device hides paused local session");
        // Resuming flips the key back to playing.
        a.paused = false;
        a.playing = true;
        assert_eq!(media_key(&a, false), Some(playing.clone()));
        // Loading the next song at a boundary keeps the key on.
        a.audio_loading = true;
        let loading = media_key(&a, false).expect("loading boundary keeps the key");
        assert!(loading.1);
        // A seek bumps the key so the notification position is pushed again.
        a.audio_loading = false;
        a.seek_serial = a.seek_serial.wrapping_add(1);
        assert_ne!(media_key(&a, false), Some(playing));
    }

    #[test]
    fn accent_and_ink_follow_custom_css_or_default() {
        crate::css::set_active(crate::css::CustomTheme::default());
        assert_eq!(accent_rgb(), GREEN);
        assert!((accent().r - Color::hex(GREEN).r).abs() < 0.001);
        assert!((ink().r - 1.0).abs() < 0.001 && (ink().g - 1.0).abs() < 0.001);
        assert!(accent_ink().r < 0.1 && accent_ink().g < 0.1);
        let (top, bottom) = accent_grad(false);
        assert!(top.r > accent().r && bottom.r < accent().r);
        let (theme, _) = crate::css::parse_css_with_stats(
            ":root { --accent: #ff0000; --text: #00ff00; --radius: 0; --muted: #aabbcc; --button-radius: 12; }",
        );
        crate::css::set_active(theme);
        assert_eq!(accent_rgb(), 0xff0000);
        let t = ink();
        assert!(t.g > 0.99 && t.r < 0.01 && t.b < 0.01);
        assert!(accent_ink().r > 0.9 && accent_ink().g > 0.9, "red accent needs light ink");
        assert!(card_radius(32.0) == 0.0);
        let m = muted(0.6);
        assert!((m.b - 0.8).abs() < 0.02 && m.a > 0.7);
        assert!(matches!(pill_corner(), Corner::Radius(r) if (r - 12.0).abs() < 0.01));
        crate::css::set_active(crate::css::CustomTheme::default());
        assert!(matches!(pill_corner(), Corner::Capsule));
        assert_eq!(accent_rgb(), GREEN);
    }

    #[test]
    fn mobile_extras_defaults_are_ready_for_the_phone() {
        let e = Extras::default();
        assert_eq!(e.bar_opacity, 88);
        assert!((e.bar_alpha() - 0.88).abs() < 0.001);
        assert_eq!(e.outline_opacity, 100);
        assert!((e.outline_alpha() - 1.0).abs() < 0.001);
        assert!(e.pulse_on && e.pulse_auto);
        assert_eq!(e.pulse_color, GREEN);
        assert_eq!(e.pulse_speed, 100);
        assert_eq!(e.pulse_bright, 100);
        assert!(e.gpu_splash);
        assert!(e.tab_labels);
        assert!(!e.amoled_idle && !e.reduce_blur && !e.no_blend && e.freeze_paused);
        let mut low = e.clone();
        low.bar_opacity = 10;
        assert!((low.bar_alpha() - 0.45).abs() < 0.001);
        let mut high = e.clone();
        high.bar_opacity = 255;
        assert!((high.bar_alpha() - 1.0).abs() < 0.001);
    }

    #[test]
    fn player_sheets_cover_lyrics_queue_dj_and_timer() {
        assert_eq!(SheetTab::ALL.len(), 4);
        assert!(SheetTab::ALL.contains(&SheetTab::Lyrics));
        assert!(SheetTab::ALL.contains(&SheetTab::Queue));
        assert!(SheetTab::ALL.contains(&SheetTab::Dj));
        assert!(SheetTab::ALL.contains(&SheetTab::Timer));
        assert_eq!(SheetTab::Dj.label(), "DJ");
    }

    #[test]
    fn launcher_icon_is_a_green_circle_with_black_waves_on_a_clear_background() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let colors = std::fs::read_to_string(format!("{root}/android/res/values/colors.xml")).unwrap();
        assert!(colors.contains(r#"<color name="ic_launcher_background">#00000000</color>"#), "adaptive background must be transparent, not a green square");
        let fg = std::fs::read_to_string(format!("{root}/android/res/drawable/ic_launcher_foreground.xml")).unwrap();
        assert_eq!(fg.matches(r##"android:fillColor="#1ED760""##).count(), 1, "one green disc");
        assert_eq!(fg.matches(r##"android:fillColor="#000000""##).count(), 3, "three black waves");
        let mono = std::fs::read_to_string(format!("{root}/android/res/drawable/ic_launcher_monochrome.xml")).unwrap();
        assert!(mono.contains("evenOdd") && mono.contains("#FFFFFF"));
        let script = std::fs::read_to_string(format!("{root}/scripts/android-assets.py")).unwrap();
        assert!(script.contains("raster_logo(size, tile=False)"), "legacy launcher bitmaps are discs, not tiles");
    }

    #[test]
    fn pulse_colour_follows_the_song_or_stays_fixed() {
        let mut e = Extras::default();
        e.pulse_auto = true;
        assert_eq!(e.pulse_rgb(Some(0x112233)), 0x112233);
        assert_eq!(e.pulse_rgb(None), GREEN);
        e.pulse_auto = false;
        e.pulse_color = 0xFF00AA;
        assert_eq!(e.pulse_rgb(Some(0x112233)), 0xFF00AA);
    }

    #[test]
    fn labels_are_cut_with_an_ellipsis() {
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("abc", 4), "abc");
        assert_eq!(fit("", 4), "");
    }

    #[test]
    fn times_are_readable() {
        assert_eq!(mmss(0), "0:00");
        assert_eq!(mmss(65_000), "1:05");
        assert_eq!(long_time(120_000), "2 min");
        assert_eq!(long_time(3_600_000), "1 hr 0 min");
        assert_eq!(long_time(5_400_000), "1 hr 30 min");
    }

    #[test]
    fn shared_links_open_pages_and_plain_words_do_not() {
        assert!(link_route("https://open.spotify.com/track/abc").is_some());
        assert!(link_route("spotify:album:xyz").is_some());
        assert!(link_route("  look at https://open.spotify.com/playlist/123  ").is_some());
        assert!(link_route("hello world").is_none());
        assert!(link_route("").is_none());
    }

    #[test]
    fn glass_switches_change_the_material() {
        let mut e = Extras::default();
        let normal = glass_mat(Look::of(&e), Material::REGULAR, None, 1.0);
        assert!(normal.refraction > 0.0);
        e.reduce_blur = true;
        let calm = glass_mat(Look::of(&e), Material::REGULAR, None, 1.0);
        assert!(calm.blur <= 3.0);
        e.no_blend = true;
        let flat = glass_mat(Look::of(&e), Material::REGULAR, None, 1.0);
        assert_eq!(flat.refraction, 0.0);
        assert_eq!(flat.outer_refraction, 0.0);
        assert_eq!(flat.dispersion, 0.0);
        assert_eq!(flat.light_spill, 0.0);
    }

    #[test]
    fn splash_shader_parses_and_validates() {
        let source = include_str!("../../../../vendor/rust-glass/src/gpu/splash.wgsl");
        let module = naga::front::wgsl::parse_str(source).expect("splash shader parses");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator.validate(&module).expect("splash shader validates");
    }

    #[test]
    fn splash_mask_is_512_by_512_bytes() {
        let mask: &[u8] = include_bytes!("../../../../assets/android/splash_waves.r8");
        assert_eq!(mask.len(), 512 * 512);
    }
}
