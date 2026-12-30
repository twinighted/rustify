//! The phone look of Rustify: the six screens of the locked prototype, the glass tab bar with
//! its mini player and outline pulse, the full-bleed player, and the settings that belong to
//! them. It replaces the Liquid Glass phone layout on narrow windows (the Poco X8).
use super::*;
use crate::menus::Menu;
use std::hash::Hash;
use std::ops::RangeInclusive;

/// Text sizes are points. The phone is about 412 points wide, whatever its pixels are.
const GREEN: Color = Color::hex(0x1ED760);
const PINK: Color = Color::hex(0xFF9ED2);
/// Presets of the fixed outline pulse colour.
const SWATCHES: [u32; 10] = [0xFF9ED2, 0xFF5E7A, 0xFFB454, 0xFFE066, 0x6EE7A0, 0x1ED760, 0x5EC8FF, 0x7C8CFF, 0xB9A0FF, 0xFFFFFF];
/// Minutes of the sleep timer choices.
const SLEEP_CHOICES: [u64; 4] = [15, 30, 45, 60];

/// Settings of the phone look. They live in [`Extras`] and are saved with the rest.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Pure black behind everything until a song plays.
    pub amoled_idle: bool,
    /// The playing song's colours wash every screen.
    pub song_colour: bool,
    /// Bars, panels and buttons are liquid glass.
    pub glass_bars: bool,
    /// URI of the playlist on the Home panel and its shortcut card. Empty until chosen.
    pub pinned: String,
    /// The ring around the tab bar breathes while music plays.
    pub pulse: bool,
    /// The pulse has a fixed colour instead of the song's.
    pub pulse_fixed: bool,
    /// RGB of the fixed pulse colour.
    pub pulse_colour: u32,
    /// Multiplier of the pulse speed. 1 is one breath every 2.4 s.
    pub pulse_speed: f32,
    /// Multiplier of the pulse brightness.
    pub pulse_brightness: f32,
    /// Opacity of the glass of the bars.
    pub bar_opacity: f32,
    /// Full quality and 120 frames a second where the phone allows it.
    pub high_performance: bool,
    /// The splash runs its GPU shader.
    pub gpu_splash: bool,
    /// Nothing animates or repaints while playback is paused.
    pub freeze_paused: bool,
    /// Names under the icons of the tab bar.
    pub tab_labels: bool,
    /// The glass mini player above the tab bar.
    pub mini_player: bool,
    /// Output level after the mix, from 0.25 to 1.
    pub post_gain: f32,
    /// Songs of a list go over into each other.
    pub crossfade: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            amoled_idle: true,
            song_colour: true,
            glass_bars: true,
            pinned: String::new(),
            pulse: true,
            pulse_fixed: false,
            pulse_colour: PINK.to_hex(),
            pulse_speed: 1.0,
            pulse_brightness: 1.0,
            bar_opacity: 1.0,
            high_performance: true,
            gpu_splash: true,
            freeze_paused: true,
            tab_labels: true,
            mini_player: true,
            post_gain: 1.0,
            crossfade: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Home,
    Search,
    Library,
}
impl Tab {
    fn index(self) -> f32 {
        match self {
            Self::Home => 0.,
            Self::Search => 1.,
            Self::Library => 2.,
        }
    }
}
const TABS: [(Tab, Icon, &str); 3] = [(Tab::Home, Icon::Home, "Home"), (Tab::Search, Icon::Search, "Search"), (Tab::Library, Icon::Library, "Library")];

/// A sheet that lies over the screens from the bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sheet {
    #[default]
    None,
    Pinned,
    Sleep,
    Palette,
}

/// Transient state of the phone look.
#[derive(Default)]
pub struct State {
    pub tab: Tab,
    /// The full player lies over everything, without tab bar.
    pub player: bool,
    pub queue: bool,
    pub settings: bool,
    pub sheet: Sheet,
    /// The sheet on screen last frame, to reset its scroll when another one opens.
    pub sheet_shown: Sheet,
    pub sheet_scroll: f32,
    pub sheet_flick: f32,
    /// Home filter: 0 All, 1 Music, 2 Podcasts.
    pub filter: u8,
    pub scroll_key: String,
    pub scroll: f32,
    pub scroll_h: f32,
    pub flick: f32,
    /// Whether the splash setting was last written for the Android shell.
    pub splash_written: Option<(bool, bool)>,
}

/// The phone look replaces the layout on narrow windows.
pub fn wanted(ctx: &Context) -> bool {
    Desk::phone(ctx)
}

/// What the Look section needs for a frame.
struct Lay {
    s: Rect,
    w: f32,
    mx: f32,
    top: f32,
    /// Lowest point the page may use: top of the mini player or tab bar.
    cut: f32,
    /// Bottom of the tab strip.
    strip: Rect,
    mini: Rect,
}

fn lay(ctx: &Context, prefs: &Prefs, mini: bool) -> Lay {
    let s = ctx.screen;
    let (w, h) = (s.width(), s.height());
    let safe = chrome::insets(ctx);
    let mx = (w * 0.05).max(16.);
    let floor = h - safe.floor().max(8.);
    let strip = rect(mx, floor - 64., w - 2. * mx, 64.);
    let m = if mini && prefs.mini_player { rect(mx, strip.top() - 8. - 56., w - 2. * mx, 56.) } else { rect(mx, strip.top() - 4., w - 2. * mx, 0.) };
    let top = safe.top.max(18.) + 8.;
    Lay { s, w, mx, top, cut: if m.height() > 0. { m.top() - 10. } else { strip.top() - 8. }, strip, mini: m }
}

// ----- text and small helpers ------------------------------------------------------------------

fn fit(ui: &mut Ui, text: &str, size: f32, w: f32) -> String {
    if w <= 4. {
        return String::new();
    }
    if ui.ctx.measure(text, size, Weight::Regular).x <= w {
        return text.to_owned();
    }
    let mut s: Vec<char> = text.chars().collect();
    while s.len() > 1 {
        s.pop();
        let cut: String = s.iter().collect::<String>().trim_end().to_owned() + "…";
        if ui.ctx.measure(&cut, size, Weight::Regular).x <= w {
            return cut;
        }
    }
    String::new()
}

/// Text from its top left corner, cut to `w`. Returns its height.
fn put(ui: &mut Ui, x: f32, y: f32, w: f32, text: &str, size: f32, color: Color) -> f32 {
    if text.is_empty() || w < 6. {
        return size * 1.25;
    }
    let s = fit(ui, text, size, w);
    let l = ui.layout_text(&s, &TextStyle::new(size));
    ui.painter().text(vec2(x, y), &l, color);
    l.size.y
}

fn put_c(ui: &mut Ui, cx: f32, y: f32, w: f32, text: &str, size: f32, color: Color) -> f32 {
    if text.is_empty() || w < 6. {
        return size * 1.25;
    }
    let s = fit(ui, text, size, w);
    let l = ui.layout_text(&s, &TextStyle::new(size));
    let x = cx - l.size.x * 0.5;
    ui.painter().text(vec2(x, y), &l, color);
    l.size.y
}

fn put_r(ui: &mut Ui, right: f32, y: f32, text: &str, size: f32, color: Color) -> f32 {
    let l = ui.layout_text(text, &TextStyle::new(size));
    let x = right - l.size.x;
    ui.painter().text(vec2(x, y), &l, color);
    l.size.y
}

fn put_left_line(ui: &mut Ui, x: f32, cy: f32, w: f32, text: &str, size: f32, color: Color) {
    put(ui, x, cy - size * 0.68, w, text, size, color);
}

fn hhmm(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn hhmm_neg(ms: u64) -> String {
    format!("-{}", hhmm(ms))
}

/// Rounded cover art of any radius.
fn cover(desk: &mut Desk, ui: &mut Ui, a: Rect, art: &ImageSet, radius: f32, fallback: Icon) {
    if !ui.clip.intersects(&a) || a.width() < 0.5 || a.height() < 0.5 {
        return;
    }
    let corner = Corner::Radius(radius);
    let loaded = desk.art.picture(ui.ctx, &desk.jobs, art, a.width().max(a.height()), desk.extra.artwork);
    let mut fresh = false;
    match loaded {
        Some((id, born, aspect, _)) => {
            let instant = born == f64::NEG_INFINITY;
            let alpha = if ui.ctx.theme.reduce_motion || instant { 1. } else { ((ui.ctx.time - born) * 3.).clamp(0., 1.) as f32 };
            if alpha < 1. {
                fresh = true;
            }
            // Keep the picture that fills the square.
            let target = (a.width() / a.height().max(1.)).max(0.01);
            let aspect = aspect.max(0.01);
            let uv = if aspect > target {
                let w = target / aspect;
                rect((1. - w) * 0.5, 0., w, 1.)
            } else {
                let h = aspect / target;
                rect(0., (1. - h) * 0.5, 1., h)
            };
            let mut p = ui.painter();
            p.fill(a, corner, Color::hex(0x1c1c22));
            p.image(a, corner, id, uv, Color::white(alpha));
        }
        None => {
            let mut p = ui.painter();
            let c = Color::hex(0x2a2a34);
            p.gradient(a, corner, c.lerp(Color::white(0.10), 0.4), c, vec2(0.6, 1.));
            p.icon(a.center(), (a.width().min(a.height()) * 0.42).max(6.), fallback, Color::white(0.42));
        }
    }
    if fresh {
        ui.ctx.request_repaint();
    }
}

// ----- backdrop --------------------------------------------------------------------------------

/// Song colour wash behind every screen.
fn backdrop(desk: &mut Desk, ctx: &mut Context, glow_img: ImageId) {
    let s = ctx.screen;
    let prefs = &desk.extra.mobile;
    let np = desk.audio.now_playing.clone();
    let song = np.as_ref().filter(|_| prefs.song_colour);
    let mut colour = PINK.to_hex();
    let mut wash = None;
    if let Some(t) = song {
        colour = t.color.or_else(|| desk.art.color(&t.art)).unwrap_or(colour);
        wash = desk.art.wash(ctx, &t.art);
    }
    let c = glow_color(colour);
    let (hue, sat, _) = c.to_hsv();
    let deep = Color::from_hsv(hue, sat * 0.55, 0.09);
    let mut p = ctx.background();
    p.fill(s, 0., Color::BLACK);
    if song.is_some() {
        if let Some(id) = wash {
            p.image(Rect::from_min_size(vec2(0., 0.), vec2(s.width(), s.height() * 0.86)), 0., id, rect(0.06, 0., 0.88, 0.88), Color::white(0.70));
        }
        p.image(Rect::from_center_size(vec2(s.width() * 0.28, s.height() * 0.02), vec2(s.width() * 1.9, s.height() * 1.2)), 0., glow_img, UV, c.fade(0.40));
        p.gradient(s, 0., c.fade(0.12), deep.fade(0.94), vec2(0.06, 1.));
        p.gradient(Rect::from_min_size(vec2(0., s.height() * 0.52), vec2(s.width(), s.height() * 0.48)), 0., deep.fade(0.), deep.fade(0.82), vec2(0.0, 1.));
    } else if !prefs.amoled_idle {
        p.gradient(s, 0., Color::hex(0x141419), Color::hex(0x050506), vec2(0.08, 1.));
    }
}

/// The volume before the post gain, the way the settings file keeps it.
pub fn pre_gain(volume: f32, gain: f32) -> f32 {
    (volume / gain.clamp(0.05, 1.)).clamp(0., 1.)
}

fn song_colour(desk: &Desk) -> Option<u32> {
    let t = desk.audio.now_playing.as_ref()?;
    Some(t.color.or_else(|| desk.art.color(&t.art)).unwrap_or(0xFF9ED2))
}

fn pulse_rgba(desk: &Desk) -> u32 {
    let p = &desk.extra.mobile;
    if p.pulse_fixed { p.pulse_colour } else { song_colour(desk).unwrap_or(0xFF9ED2) }
}

/// Breathing of the outline, from 0.35 to 0.95, `t` seconds into the breath.
fn breath(seconds: f64, speed: f32) -> f32 {
    let period = 2.4 / speed.clamp(0.4, 2.5) as f64;
    let phase = (seconds / period).rem_euclid(1.0);
    0.35 + 0.6 * (0.5 - 0.5 * (std::f64::consts::TAU * phase).cos()) as f32
}

/// Whether the outline breathes this frame.
fn pulse_moving(desk: &Desk) -> bool {
    let p = &desk.extra.mobile;
    p.pulse && (desk.audio.is_on() || (desk.audio.now_playing.is_some() && !p.freeze_paused))
}

// ----- glass play buttons and pieces -----------------------------------------------------------

fn pills(ui: &mut Ui, list: &[(Rect, Response)]) {
    if list.is_empty() {
        return;
    }
    {
        let mut p = ui.painter();
        for (r, _) in list {
            p.shadow(r.expand(2.), Corner::Capsule, 11., Color::white(0.30));
        }
    }
    let shapes: Vec<GlassShape> = list.iter().map(|(r, _)| GlassShape::new(*r, Corner::Capsule)).collect();
    let mut g = Glass::group(shapes, Material::CLEAR);
    g.fuse = 0.;
    g.opacity = 1.;
    let key = (list[0].0.min.x.to_bits(), list[0].0.min.y.to_bits(), list.len());
    ui.ctx.prepare_glass(ui.make_id(("play-pills", key)), &mut g, false);
    ui.painter().glass(&g);
    let mut p = ui.painter();
    for (r, res) in list {
        let a = if res.held { 0.7 } else { 1. };
        p.fill(*r, Corner::Capsule, Color::white(0.10));
        p.stroke(r.shrink(0.7), Corner::Capsule, 1.5, Color::white(0.95 * a));
        p.icon(r.center() + vec2(0.6, 0.), r.width().min(r.height()) * 0.40, Icon::Play, Color::white(0.98));
    }
}

fn pill(ui: &mut Ui, key: impl Hash, r: Rect, label: &str, on: bool) -> Response {
    let res = ui.interact(ui.make_id(key), r, Sense::Click);
    let mut p = ui.painter();
    if on {
        p.fill(r, Corner::Capsule, GREEN);
    } else {
        p.fill(r, Corner::Capsule, Color::white(0.14));
        p.stroke(r, Corner::Capsule, 1., Color::white(0.25));
    }
    drop(p);
    let l = ui.layout_text(label, &TextStyle::new(14.));
    ui.painter().text_centered(r, &l, if on { Color::BLACK } else { Color::white(0.95) }, 1.);
    res
}

fn icon_button(ui: &mut Ui, key: impl Hash, r: Rect, icon: Icon, size: f32, color: Color) -> Response {
    let res = ui.interact(ui.make_id(key), r, Sense::Click);
    let c = if res.held { Color::white(0.18) } else { Color::TRANSPARENT };
    if c.a > 0.001 {
        ui.painter().fill(r, Corner::Capsule, c);
    }
    ui.painter().icon(r.center(), size, icon, color);
    res
}

fn scroll_input(ui: &mut Ui, view: Rect, content_h: f32, scroll: &mut f32, flick: &mut f32) {
    scroll_area(ui, "mobile-scroll", view, content_h, scroll, flick);
}

fn scroll_area(ui: &mut Ui, key: &'static str, view: Rect, content_h: f32, scroll: &mut f32, flick: &mut f32) {
    let id = ui.make_id(key);
    let wheel = ui.scroll_wheel(id, view, false, true);
    let touch = ui.ctx.touch_scroll(id, ui.layer, false, true);
    let fl = ui.ctx.take_touch_flick(id, 1);
    if fl != 0. {
        *flick = fl;
    }
    if ui.ctx.input.pressed {
        *flick = 0.;
    }
    let dt = ui.ctx.dt.clamp(0.0, 0.05) as f32;
    let drag = wheel.y + touch.y;
    if drag != 0. {
        *flick = 0.;
    }
    let mut coast = 0.;
    if *flick != 0. && touch.y == 0. {
        coast = *flick;
        *flick *= (1. - 5. * dt).max(0.);
        if flick.abs() < 10. {
            *flick = 0.;
        }
        ui.ctx.request_repaint();
    }
    let max = (content_h - view.height()).max(0.);
    *scroll = (*scroll - drag - coast * dt).clamp(0., max);
}

/// A toggle row. Returns true when it changed.
fn toggle(ui: &mut Ui, key: impl Hash, a: Rect, label: &str, on: &mut bool, hint: Option<&str>) -> bool {
    let r = ui.interact(ui.make_id(key), a, Sense::Click);
    let sw = rect(a.right() - 48., a.top() + 14., 48., 28.);
    let t = ui.ctx.animate_bool(r.id.with("knob"), *on, Tuning::SNAP).clamp(0., 1.);
    {
        let mut p = ui.painter();
        p.fill(sw, Corner::Capsule, if *on { GREEN } else { Color::white(0.20) });
        let kx = sw.left() + 14. + t * 20.;
        p.fill(Rect::from_center_size(vec2(kx, sw.center().y), Vec2::splat(24.)), Corner::Capsule, Color::white(0.98));
    }
    put_left_line(ui, a.left(), a.top() + 20., a.width() - 62., label, 16., Color::white(0.95));
    if let Some(h) = hint {
        put(ui, a.left(), a.top() + 38., a.width() - 62., h, 11.5, Color::white(0.5));
    }
    if r.clicked() {
        *on = !*on;
        ui.ctx.request_repaint();
        true
    } else {
        false
    }
}

/// A slider row with its name above the track. Returns true when the value changed.
fn slider(ui: &mut Ui, key: impl Hash, a: Rect, label: &str, value: &mut f32, range: RangeInclusive<f32>, step: f32, shown: &str) -> bool {
    let (lo, hi) = (*range.start(), *range.end());
    let track = rect(a.left(), a.top() + 36., a.width(), 6.);
    let hit = track.expand2(vec2(8., 16.));
    let r = ui.interact(ui.make_id(key), hit, Sense::Drag);
    let mut changed = false;
    if (r.held || r.clicked) && r.pointer.is_some() {
        if let Some(p) = r.pointer {
            let raw = ((p.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
            let mut v = lo + raw * (hi - lo);
            if step > 0. {
                v = ((v - lo) / step).round() * step + lo;
            }
            let v = v.clamp(lo, hi);
            if (v - *value).abs() > 0.0001 {
                *value = v;
                changed = true;
            }
        }
    }
    let frac = ((*value - lo) / (hi - lo).max(0.0001)).clamp(0., 1.);
    put(ui, a.left(), a.top(), a.width() * 0.7, label, 16., Color::white(0.95));
    let shown_l = ui.layout_text(shown, &TextStyle::new(13.));
    {
        let mut p = ui.painter();
        p.text(vec2(a.right() - shown_l.size.x, a.top() + 3.), &shown_l, Color::white(0.62));
        p.fill(track, Corner::Capsule, Color::white(0.20));
        let kx = track.left() + frac * track.width();
        if kx > track.left() + 1. {
            p.fill(rect(track.left(), track.top(), kx - track.left(), track.height()), Corner::Capsule, Color::white(0.94));
        }
        p.fill(Rect::from_center_size(vec2(kx, track.center().y), Vec2::splat(18.)), Corner::Capsule, Color::white(0.98));
    }
    changed
}

// ----- shell ------------------------------------------------------------------------------------

/// Whether the phone shell draws this frame's screen itself, or leaves the page to the old renderer.
fn custom_screen(desk: &Desk) -> bool {
    let ui = &desk.v.mobile;
    if ui.queue || ui.settings || matches!(desk.route, Route::Settings) {
        return true;
    }
    match &desk.route {
        Route::Home(_) | Route::Search(_) | Route::Library(_) | Route::Files => true,
        Route::Item(..) => matches!(desk.pages.get(&desk.route).map(AsRef::as_ref), Some(Page::Album(_) | Page::List(_) | Page::Artist(_) | Page::Track(_))),
        _ => false,
    }
}

/// Draws the whole phone frame.
pub fn shell(desk: &mut Desk, ctx: &mut Context, g: ImageId) {
    if ctx.text.has_family("Fredoka One") {
        ctx.text.set_family("Fredoka One", true);
    }
    ctx.theme.dark = true;
    ctx.theme.reduce_motion = desk.extra.reduce;
    sync_splash(desk, ctx);
    let playing = desk.audio.is_on();
    if planned(desk) {
        ctx.quality = Quality::Full;
    }
    // A sleep timer runs only while music plays.
    if matches!(desk.v.sleep, Some(SleepTimer::Minutes { .. })) && !playing {
        desk.v.sleep = None;
    }
    if let Some(SleepTimer::Minutes { until, .. }) = desk.v.sleep {
        let left = until.saturating_duration_since(Instant::now());
        ctx.request_repaint_after(left.max(Duration::from_millis(50)));
    }
    // The queue and the settings are screens of their own.
    if matches!(desk.route, Route::Settings) {
        desk.v.mobile.settings = true;
    }
    let prefs = desk.extra.mobile.clone();
    let l = lay(ctx, &prefs, true);
    let key = format!("{:?}|{}|{}|{}", desk.route, desk.v.mobile.queue, desk.v.mobile.settings, desk.v.mobile.tab as u8);
    if desk.v.mobile.scroll_key != key {
        desk.v.mobile.scroll_key = key;
        desk.v.mobile.scroll = 0.;
        desk.v.mobile.scroll_h = 0.;
        desk.v.mobile.flick = 0.;
    }
    backdrop(desk, ctx, g);
    let player_open = desk.v.mobile.player && desk.audio.now_playing.is_some();
    if !player_open {
        if custom_screen(desk) || desk.v.mobile.queue || desk.v.mobile.settings {
            region(ctx, "mobile", ctx.screen, |ui| screens(desk, ui, &l));
        } else {
            let body = rect(l.mx, l.top, l.w - 2. * l.mx, (l.cut - l.top).max(80.));
            desk.v.floating = Default::default();
            desk.content(ctx, body, 1., (16., 0.), (16., 0.), (28., 72.), 1., 0.);
        }
        let id = Id::new("mobile-dock");
        let layer = ctx.layer(id, Order::Bar);
        let screen = ctx.screen;
        let mut ui = Ui::new(ctx, layer, id, screen);
        dock(desk, &mut ui, &l);
    } else {
        region(ctx, "mobile-player", ctx.screen, |ui| player(desk, ui, &l));
    }
    // Sheets lie over the dock.
    if desk.v.mobile.sheet != Sheet::None {
        let id = Id::new("mobile-sheet");
        let layer = ctx.layer(id, Order::Modal);
        let screen = ctx.screen;
        let mut ui = Ui::new(ctx, layer, id, screen);
        sheet(desk, &mut ui, &l);
    }
}

fn planned(desk: &Desk) -> bool {
    desk.extra.mobile.high_performance && (desk.audio.is_on() || desk.v.mobile.player)
}

/// Writes the splash setting where the Android shell reads it at the next start.
fn sync_splash(desk: &mut Desk, _ctx: &mut Context) {
    let on = desk.extra.mobile.gpu_splash;
    let high_fps = desk.extra.mobile.high_performance;
    if desk.v.mobile.splash_written == Some((on, high_fps)) {
        return;
    }
    desk.v.mobile.splash_written = Some((on, high_fps));
    // The Android shell reads this at the next start, before the splash is built.
    #[cfg(target_os = "android")]
    {
        let dir = rustify_core::user_data::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let body = format!("{{\"shader\":{on},\"high_fps\":{high_fps}}}");
        let _ = std::fs::write(dir.join("splash.json"), body);
    }
}

fn screens(desk: &mut Desk, ui: &mut Ui, l: &Lay) {
    let view = rect(0., l.top, l.w, (l.cut - l.top).max(80.));
    if desk.v.mobile.queue {
        queue_screen(desk, ui, l, view);
    } else if desk.v.mobile.settings || matches!(desk.route, Route::Settings) {
        settings_screen(desk, ui, l, view);
    } else {
        match desk.route.clone() {
            Route::Home(_) => home(desk, ui, l, view),
            Route::Search(_) => search(desk, ui, l, view),
            Route::Library(_) => library(desk, ui, l, view),
            Route::Files => files(desk, ui, l, view),
            Route::Item(..) => match desk.pages.get(&desk.route).cloned() {
                Some(p) => match p.as_ref() {
                    Page::Album(_) | Page::List(_) | Page::Track(_) => record(desk, ui, l, view, &p),
                    Page::Artist(_) => artist(desk, ui, l, view, &p),
                    _ => {}
                },
                None => {
                    let cy = view.top() + 120.;
                    put_c(ui, l.w * 0.5, cy, l.w - 60., "Loading…", 16., Color::white(0.6));
                }
            },
            _ => {}
        }
    }
}

// ----- dock: mini player, tab bar, pulse --------------------------------------------------------

fn switch_tab(desk: &mut Desk, ctx: &mut Context, tab: Tab) {
    let ui = &mut desk.v.mobile;
    ui.tab = tab;
    ui.queue = false;
    ui.settings = false;
    ui.player = false;
    ui.sheet = Sheet::None;
    let r = match tab {
        Tab::Home => Route::home(),
        Tab::Search => Route::Search(String::new()),
        Tab::Library => Route::library(),
    };
    ctx.set_focus(None);
    if desk.route != r {
        desk.go(r);
    }
    ctx.request_repaint();
}

fn dock(desk: &mut Desk, ui: &mut Ui, l: &Lay) {
    let prefs = desk.extra.mobile.clone();
    let strip = l.strip;
    // Outline pulse around the strip, in the playing song's colour.
    let moving = pulse_moving(desk);
    if prefs.pulse && desk.audio.now_playing.is_some() {
        let a = if moving || !prefs.freeze_paused { breath(ui.ctx.time, prefs.pulse_speed) } else { 0.35 } * prefs.pulse_brightness;
        let a = a.clamp(0., 1.);
        let col = glow_color(pulse_rgba(desk));
        let (hue, sat, _) = col.to_hsv();
        let col = Color::from_hsv(hue, sat, 1.);
        let ring = strip.expand(2.);
        {
            let mut p = ui.painter();
            p.shadow(ring, Corner::Capsule, 10., col.fade(a * 0.55));
            p.stroke(ring, Corner::Capsule, 2.2, col.fade(a));
        }
    }
    // The strip: one clear glass bar with all tabs.
    let mut g = Glass::new(strip, Corner::Capsule, Material { tint: Some(Color::white(0.06)), ..Material::CLEAR });
    g.opacity = prefs.bar_opacity;
    if prefs.glass_bars {
        ui.ctx.prepare_glass(ui.make_id("tab-strip"), &mut g, false);
        ui.painter().glass(&g);
    } else {
        ui.painter().fill(strip, Corner::Capsule, Color::hex(0x121216).fade(0.94));
    }
    ui.painter().stroke(strip.shrink(0.6), Corner::Capsule, 1.2, Color::white(0.30));
    // The sliding bubble. A finger that holds and drags the strip moves it.
    let drag = ui.interact(ui.make_id("tab-drag"), strip, Sense::Drag);
    let third = strip.width() / 3.;
    let mut target = desk.v.mobile.tab.index();
    let mut dragging = false;
    if let Some(p) = drag.pointer {
        if drag.held && strip.expand2(vec2(0., 14.)).contains(p) {
            target = ((p.x - strip.left()) / third - 0.5).clamp(0., 2.);
            dragging = true;
        }
    }
    let pos = ui.ctx.animate(Id::new("tab-bubble"), target, Tuning::new(0.26, 1.0)).clamp(0., 2.);
    // The bubble slide runs at full pace; the slow breath only needs a few frames a second.
    if dragging || (pos - target).abs() > 0.002 {
        ui.ctx.request_repaint_after(Duration::from_millis(16));
    } else if moving {
        ui.ctx.request_repaint_after(Duration::from_millis(if prefs.high_performance { 50 } else { 100 }));
    }
    let bw = third - 6.;
    let bubble = Rect::from_center_size(vec2(strip.left() + (pos + 0.5) * third, strip.center().y), vec2(bw, strip.height() - 10.));
    {
        let mut p = ui.painter();
        p.shadow(bubble, Corner::Capsule, 12., Color::white(0.42));
    }
    let mut bg = Glass::new(bubble, Corner::Capsule, Material::BLOB);
    bg.opacity = prefs.bar_opacity;
    if let Some(p) = drag.pointer.filter(|_| dragging) {
        bg.glow = Some((p, 0.9));
    }
    if dragging {
        bg.light_bend = 0.35;
        bg.shadow_boost = 0.3;
    }
    if prefs.glass_bars {
        ui.ctx.prepare_glass(ui.make_id("tab-bubble"), &mut bg, false);
        ui.painter().glass(&bg);
    } else {
        ui.painter().fill(bubble, Corner::Capsule, Color::white(0.16));
    }
    ui.painter().stroke(bubble.shrink(0.6), Corner::Capsule, 1.6, Color::white(0.92));
    // Icon and name of each tab. They ride with the bubble so they stay legible on it.
    for (i, (_, icon, name)) in TABS.iter().enumerate() {
        let cx = strip.left() + (i as f32 + 0.5) * third;
        let lit = (1. - (pos - i as f32).abs()).clamp(0., 1.);
        let col = Color::white(0.66 + 0.34 * lit);
        let (iy, ty) = if prefs.tab_labels { (strip.center().y - 12., strip.center().y + 4.) } else { (strip.center().y, strip.center().y + 40.) };
        ui.painter().icon(vec2(cx, iy), 20., *icon, col);
        if prefs.tab_labels {
            let l = ui.layout_text(name, &TextStyle::new(11.5));
            let x = cx - l.size.x * 0.5;
            ui.painter().text(vec2(x, ty), &l, col);
        }
    }
    // A tap or the end of a drag chooses the tab under the finger.
    if drag.clicked || drag.released {
        if let Some(p) = drag.pointer {
            let i = ((p.x - strip.left()) / third).clamp(0., 2.999) as usize;
            let tab = TABS[i.min(2)].0;
            if tab != desk.v.mobile.tab || desk.v.mobile.queue || desk.v.mobile.settings || desk.v.mobile.player {
                switch_tab(desk, ui.ctx, tab);
            }
        }
    }
    // The glass mini player above it.
    if l.mini.height() > 0. {
        let m = l.mini;
        let np = desk.audio.now_playing.clone();
        let mut mg = Glass::new(m, Corner::Capsule, Material { tint: Some(Color::white(0.05)), ..Material::CLEAR });
        mg.opacity = prefs.bar_opacity;
        if prefs.glass_bars {
            ui.ctx.prepare_glass(ui.make_id("mini-pill"), &mut mg, false);
            ui.painter().glass(&mg);
        } else {
            ui.painter().fill(m, Corner::Capsule, Color::hex(0x16161a).fade(0.95));
        }
        ui.painter().stroke(m.shrink(0.6), Corner::Capsule, 1.2, Color::white(0.30));
        let cv = rect(m.left() + 8., m.top() + 8., 40., 40.);
        let title = np.as_ref().map(|t| t.title.clone()).unwrap_or_else(|| "Nothing playing".into());
        let sub = np.as_ref().map(|t| t.artist_names.clone()).unwrap_or_else(|| "Pick a song to start".into());
        match &np {
            Some(t) => cover(desk, ui, cv, &t.art, 10., Icon::Music),
            None => cover(desk, ui, cv, &ImageSet::default(), 10., Icon::Music),
        }
        let bx = cv.right() + 10.;
        let tx_w = (m.right() - 86. - bx).max(20.);
        put(ui, bx, m.top() + 10., tx_w, &title, 14.5, Color::white(0.96));
        put(ui, bx, m.top() + 29., tx_w, &sub, 11.5, Color::white(0.62));
        let playing = desk.audio.is_on();
        let pause_rect = rect(m.right() - 86., m.center().y - 18., 38., 36.);
        let next_rect = rect(m.right() - 44., m.center().y - 18., 36., 36.);
        let pr = icon_button(ui, "mini-pause", pause_rect, if playing { Icon::Pause } else { Icon::Play }, 20., Color::white(0.95));
        let nr = icon_button(ui, "mini-next", next_rect, Icon::Forward, 20., Color::white(0.95));
        let open = ui.interact(ui.make_id("mini-open"), rect(m.left(), m.top(), m.width() - 92., m.height()), Sense::Click);
        if pr.clicked() {
            desk.toggle();
        } else if nr.clicked() {
            desk.player.next();
        } else if open.clicked() && np.is_some() {
            desk.v.mobile.player = true;
            ui.ctx.request_repaint();
        }
    }
}

// ----- sheets -----------------------------------------------------------------------------------

fn sheet(desk: &mut Desk, ui: &mut Ui, l: &Lay) {
    let s = l.s;
    let kind = desk.v.mobile.sheet;
    if desk.v.mobile.sheet_shown != kind {
        desk.v.mobile.sheet_shown = kind;
        desk.v.mobile.sheet_scroll = 0.;
        desk.v.mobile.sheet_flick = 0.;
    }
    let scrim = ui.interact(ui.make_id("sheet-scrim"), s, Sense::Click);
    ui.painter().fill(s, 0., Color::black(0.56));
    if scrim.clicked() {
        desk.v.mobile.sheet = Sheet::None;
        return;
    }
    let rows: usize = match kind {
        Sheet::Pinned => playlist_choices(desk).len().max(1),
        Sheet::Sleep => SLEEP_CHOICES.len() + 1,
        Sheet::Palette => 2,
        Sheet::None => return,
    };
    let row_h = 54.;
    let head = 58.;
    let sh = (head + rows as f32 * row_h + 12.).min(s.height() * 0.78);
    let panel = rect(l.mx, s.bottom() - sh - 6., s.width() - 2. * l.mx, sh);
    {
        let mut p = ui.painter();
        p.shadow(panel, 28., 26., Color::black(0.5));
        p.fill(panel, 28., Color::hex(0x1b1b21).fade(0.97));
        p.stroke(panel.shrink(0.6), 28., 1.2, Color::white(0.14));
    }
    let title = match kind {
        Sheet::Pinned => "Pin a playlist",
        Sheet::Sleep => "Sleep timer",
        Sheet::Palette => "Pulse colour",
        Sheet::None => "",
    };
    put(ui, panel.left() + 20., panel.top() + 16., panel.width() - 40., title, 20., Color::white(0.96));
    let close = icon_button(ui, "sheet-close", rect(panel.right() - 46., panel.top() + 8., 38., 38.), Icon::Close, 18., Color::white(0.7));
    if close.clicked() {
        desk.v.mobile.sheet = Sheet::None;
        return;
    }
    let list = rect(panel.left() + 8., panel.top() + head, panel.width() - 16., sh - head - 8.);
    let mut y = list.top();
    match kind {
        Sheet::Pinned => {
            let choices = playlist_choices(desk);
            let content_h = choices.len().max(1) as f32 * row_h;
            scroll_area(ui, "sheet-scroll", list, content_h, &mut desk.v.mobile.sheet_scroll, &mut desk.v.mobile.sheet_flick);
            let scroll = desk.v.mobile.sheet_scroll;
            let mut y = list.top() - scroll;
            let mut picked: Option<String> = None;
            if choices.is_empty() {
                put(ui, list.left() + 12., y + 12., list.width() - 24., "Loading your playlists…", 15., Color::white(0.6));
            }
            let keep = ui.clip;
            ui.clip = list;
            for (uri, name, art) in &choices {
                let r = rect(list.left(), y, list.width(), row_h);
                if r.bottom() > list.top() - 1. && r.top() < list.bottom() + 1. {
                    let res = ui.interact(ui.make_id(("pin-choice", uri.as_str())), r, Sense::Click);
                    if res.held {
                        ui.painter().fill(r, 14., Color::white(0.09));
                    }
                    cover(desk, ui, rect(r.left() + 8., y + 9., 36., 36.), art, 9., Icon::Music);
                    put_left_line(ui, r.left() + 54., r.center().y, r.width() - 100., name, 16., Color::white(0.95));
                    let current = pinned_now(desk) == *uri;
                    if current {
                        ui.painter().icon(vec2(r.right() - 26., r.center().y), 20., Icon::Check, GREEN);
                    }
                    if res.clicked() {
                        picked = Some(uri.clone());
                    }
                }
                y += row_h;
            }
            ui.clip = keep;
            if let Some(uri) = picked {
                desk.extra.mobile.pinned = uri.clone();
                desk.v.mobile.sheet = Sheet::None;
                desk.ensure(&Route::item(&uri));
                desk.save();
                ui.ctx.request_repaint();
            }
        }
        Sheet::Sleep => {
            let mut chosen: Option<Option<u64>> = None;
            let now = match desk.v.sleep {
                Some(SleepTimer::Minutes { minutes, .. }) => Some(minutes),
                _ => None,
            };
            let labels: Vec<(Option<u64>, String)> = std::iter::once((None, "Off".to_owned())).chain(SLEEP_CHOICES.iter().map(|&m| (Some(m), format!("{m} minutes")))).collect();
            for (m, label) in &labels {
                let r = rect(list.left(), y, list.width(), row_h);
                let res = ui.interact(ui.make_id(("sleep-choice", label.as_str())), r, Sense::Click);
                if res.held {
                    ui.painter().fill(r, 14., Color::white(0.09));
                }
                put_left_line(ui, r.left() + 12., r.center().y, r.width() - 56., label, 16., Color::white(0.95));
                let on = match (m, now) {
                    (None, None) => true,
                    (Some(m), Some(n)) => *m == n,
                    _ => false,
                };
                if on {
                    ui.painter().icon(vec2(r.right() - 26., r.center().y), 20., Icon::Check, GREEN);
                }
                if res.clicked() {
                    chosen = Some(*m);
                }
                y += row_h;
            }
            if let Some(choice) = chosen {
                match choice {
                    None => {
                        desk.v.mobile.sheet = Sheet::None;
                        desk.clear_sleep(Some(ui.ctx));
                    }
                    Some(m) => {
                        if desk.audio.is_on() {
                            desk.v.mobile.sheet = Sheet::None;
                            desk.set_sleep_minutes(ui.ctx, m);
                        } else {
                            ui.ctx.toast(Some(Icon::Clock), "Play a song first. The timer runs only while music plays.");
                        }
                    }
                }
            }
        }
        Sheet::Palette => {
            let cols = 5usize;
            let cell = (list.width() / cols as f32).min(64.);
            let total_w = cell * cols as f32;
            let x0 = list.left() + (list.width() - total_w) * 0.5;
            let mut picked = None;
            for (i, c) in SWATCHES.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                let ctr = vec2(x0 + (col as f32 + 0.5) * cell, list.top() + 36. + row as f32 * 62.);
                let r = Rect::from_center_size(ctr, Vec2::splat(44.));
                let res = ui.interact(ui.make_id(("swatch", i)), r.expand(6.), Sense::Click);
                ui.painter().fill(r, Corner::Capsule, Color::hex(*c));
                let on = Color::hex(*c).to_hex() == Color::hex(desk.extra.mobile.pulse_colour).to_hex();
                ui.painter().stroke(if on { r.expand(3.) } else { r }, Corner::Capsule, if on { 2.5 } else { 1.2 }, Color::white(if on { 0.95 } else { 0.28 }));
                if on {
                    ui.painter().icon(ctr, 18., Icon::Check, if Color::hex(*c).luma() > 0.6 { Color::BLACK } else { Color::WHITE });
                }
                if res.clicked() {
                    picked = Some(*c);
                }
            }
            if let Some(c) = picked {
                desk.extra.mobile.pulse_colour = c;
                desk.extra.mobile.pulse_fixed = true;
                desk.v.mobile.sheet = Sheet::None;
                desk.save();
                ui.ctx.request_repaint();
            }
        }
        Sheet::None => {}
    }
}

fn playlist_choices(desk: &Desk) -> Vec<(String, String, ImageSet)> {
    let mut out = Vec::new();
    if let Some(Page::List(l)) = desk.pages.get(&Route::item(LIKED)).map(AsRef::as_ref) {
        out.push((Route::item(LIKED).uri().to_owned(), l.title.clone(), l.art.clone()));
    }
    if let Some(Page::Library(lib)) = desk.pages.get(&Route::library()).map(AsRef::as_ref) {
        for it in &lib.items {
            if it.kind == LibraryKind::Playlist && !out.iter().any(|(u, ..)| *u == it.uri) {
                out.push((it.uri.clone(), it.name.clone(), it.art.clone()));
            }
        }
    }
    out
}

fn pinned_now(desk: &Desk) -> String {
    let p = &desk.extra.mobile.pinned;
    if p.is_empty() {
        Route::item(LIKED).uri().to_owned()
    } else {
        p.clone()
    }
}

// ----- Home -------------------------------------------------------------------------------------

enum ShortcutPlay {
    Route(Route),
    Recent(RecentItem),
    List(String, String, Vec<Track>, usize),
}

struct Shortcut {
    title: String,
    art: ImageSet,
    fallback: Icon,
    open: Route,
    play: ShortcutPlay,
}

fn is_podcast(t: &Track) -> bool {
    t.uri.starts_with("spotify:episode:") || t.uri.starts_with("spotify:show:")
}

fn pinned_page(desk: &Desk) -> (Route, Option<(String, ImageSet, Vec<Track>, u64)>) {
    let uri = pinned_now(desk);
    let route = Route::item(&uri);
    let page = desk.pages.get(&route).cloned();
    let info = match page.as_deref() {
        Some(Page::List(l)) => Some((l.title.clone(), l.art.clone(), l.tracks.clone(), l.total_tracks.max(l.tracks.len() as u64))),
        Some(Page::Album(a)) => Some((a.title.clone(), a.art.clone(), a.tracks.clone(), a.tracks.len() as u64)),
        _ => None,
    };
    (route, info)
}

fn home(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect) {
    // Everything this screen shows comes from pages that load in the background.
    desk.ensure(&Route::library());
    desk.ensure(&Route::item(LIKED));
    desk.ensure(&Route::Profile);
    let (pin_route, mut pin) = pinned_page(desk);
    if pin.is_none() {
        desk.ensure(&pin_route);
        pin = pinned_page(desk).1;
    }
    // The first playlist of the library is the pinned one until a choice was made.
    if desk.extra.mobile.pinned.is_empty() {
        if let Some(Page::Library(lib)) = desk.pages.get(&Route::library()).map(AsRef::as_ref) {
            if let Some(it) = lib.items.iter().find(|i| i.kind == LibraryKind::Playlist) {
                desk.extra.mobile.pinned = it.uri.clone();
                desk.save();
            }
        }
    }
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let scroll = desk.v.mobile.scroll;
    let clip = ui.clip;
    ui.clip = view;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    let bottom;
    // Greeting and profile circle.
    let avatar = match desk.pages.get(&Route::Profile).map(AsRef::as_ref) {
        Some(Page::Profile(p)) => p.avatar.clone(),
        _ => ImageSet::default(),
    };
    put(ui, mx, y + 4., cw - 56., "Good evening", 26., Color::white(0.97));
    let prof = rect(l.w - mx - 40., y, 40., 40.);
    cover(desk, ui, prof, &avatar, 20., Icon::User);
    ui.painter().stroke(prof, Corner::Capsule, 1.2, Color::white(0.30));
    let open_profile = ui.interact(ui.make_id("home-profile"), prof, Sense::Click).clicked();
    y += 52.;
    // Filter pills: All, Music, Podcasts.
    let mut fx = mx;
    for (i, label) in ["All", "Music", "Podcasts"].iter().enumerate() {
        let w = ui.ctx.measure(label, 14., Weight::Regular).x + 30.;
        let r = rect(fx, y, w, 34.);
        let on = desk.v.mobile.filter == i as u8;
        if pill(ui, ("home-filter", i), r, label, on).clicked() {
            desk.v.mobile.filter = i as u8;
            ui.ctx.request_repaint();
        }
        fx += w + 8.;
    }
    y += 46.;
    // Shortcut cards: Liked Songs, the latest song, Downloads and the pinned playlist. 2 x 2.
    let liked = match desk.pages.get(&Route::item(LIKED)).map(AsRef::as_ref) {
        Some(Page::List(p)) => (p.title.clone(), p.art.clone()),
        _ => ("Liked Songs".to_owned(), ImageSet::default()),
    };
    let (pin_title, pin_art) = pin.as_ref().map(|(t, a, ..)| (t.clone(), a.clone())).unwrap_or_else(|| ("Pinned playlist".to_owned(), ImageSet::default()));
    let mut cards: Vec<Shortcut> = vec![Shortcut {
        title: liked.0.clone(),
        art: liked.1.clone(),
        fallback: Icon::Heart,
        open: Route::item(LIKED),
        play: ShortcutPlay::Route(Route::item(LIKED)),
    }];
    if let Some(rec) = desk.extra.played.first().cloned() {
        let open = Route::link(&rec.uri).unwrap_or_else(|| Route::Search(rec.title.clone()));
        cards.push(Shortcut { title: rec.title.clone(), art: rec.art.clone(), fallback: Icon::Music, open, play: ShortcutPlay::Recent(rec) });
    } else if let Some((title, _art, tracks, _)) = pin.as_ref() {
        let first = tracks.iter().find(|t| !is_podcast(t)).cloned();
        if let Some(t) = first {
            cards.push(Shortcut {
                title: t.title.clone(),
                art: t.art.clone(),
                fallback: Icon::Music,
                open: pin_route.clone(),
                play: ShortcutPlay::List(title.clone(), pin_route.uri().to_owned(), tracks.clone(), tracks.iter().position(|x| x.uri == t.uri).unwrap_or(0)),
            });
        }
    }
    cards.push(Shortcut { title: "Downloads".into(), art: ImageSet::default(), fallback: Icon::Download, open: Route::Files, play: ShortcutPlay::Route(Route::Files) });
    cards.push(Shortcut { title: pin_title.clone(), art: pin_art.clone(), fallback: Icon::Music, open: pin_route.clone(), play: ShortcutPlay::Route(pin_route.clone()) });
    let gap = 12.;
    let card_w = (cw - gap) * 0.5;
    let card_h = 108.;
    let mut opened: Option<Route> = None;
    let mut played: Option<usize> = None;
    let mut play_btns: Vec<(Rect, Response)> = Vec::new();
    for (i, c) in cards.iter().enumerate().take(4) {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let r = rect(mx + col * (card_w + gap), y + row * (card_h + gap), card_w, card_h);
        if r.bottom() < view.top() - 20. || r.top() > view.bottom() + 20. {
            continue;
        }
        let res = ui.interact(ui.make_id(("shortcut", i)), r, Sense::Click);
        let mut p = ui.painter();
        p.shadow(r, 24., 14., Color::black(0.35));
        p.fill(r, 24., Color::hex(0x202027).fade(0.88));
        p.stroke(r.shrink(0.6), 24., 1.2, Color::white(0.12));
        drop(p);
        cover(desk, ui, rect(r.left() + 10., r.top() + 10., 58., 58.), &c.art, 14., c.fallback);
        let name_x = r.left() + 10.;
        put(ui, name_x, r.bottom() - 38., r.width() - 64., &c.title, 15.5, Color::white(0.96));
        let pr = rect(r.right() - 48., r.bottom() - 50., 40., 40.);
        let resp = ui.interact(ui.make_id(("shortcut-play", i)), pr, Sense::Click);
        play_btns.push((pr, resp));
        if res.clicked() {
            opened = Some(c.open.clone());
        }
        if resp.clicked() {
            played = Some(i);
        }
    }
    pills(ui, &play_btns);
    y += 2. * (card_h + gap) + 10.;
    // Pinned playlist panel.
    put(ui, mx + 4., y, cw - 8., "Pinned playlist", 20., Color::white(0.96));
    y += 32.;
    let rows: Vec<(usize, Track)> = match &pin {
        Some((_, _, tracks, _)) => match desk.v.mobile.filter {
            2 => tracks.iter().enumerate().filter(|(_, t)| is_podcast(t)).take(3).map(|(i, t)| (i, t.clone())).collect(),
            1 => tracks.iter().enumerate().filter(|(_, t)| !is_podcast(t)).take(3).map(|(i, t)| (i, t.clone())).collect(),
            _ => tracks.iter().enumerate().take(3).map(|(i, t)| (i, t.clone())).collect(),
        },
        None => Vec::new(),
    };
    let panel_h = 108. + rows.len().max(1) as f32 * 54. + 6.;
    let panel = rect(mx, y, cw, panel_h);
    if panel.top() < view.bottom() + 20. {
        let mut g = Glass::new(panel, 28., Material { tint: Some(Color::white(0.05)), ..Material::REGULAR });
        g.opacity = 0.88;
        if desk.extra.mobile.glass_bars {
            // The panel may be lower than the window clip while it scrolls; keep its glass inside.
            ui.ctx.prepare_glass(ui.make_id("pinned-panel"), &mut g, false);
            ui.painter().glass(&g);
        } else {
            ui.painter().fill(panel, 28., Color::hex(0x1c1c22).fade(0.92));
        }
        ui.painter().stroke(panel.shrink(0.6), 28., 1.2, Color::white(0.16));
        let cv = rect(panel.left() + 14., panel.top() + 14., 62., 62.);
        cover(desk, ui, cv, pin.as_ref().map(|p| &p.1).unwrap_or(&ImageSet::default()), 16., Icon::Music);
        let tx = cv.right() + 12.;
        let count = pin.as_ref().map(|p| p.3).unwrap_or(0);
        put(ui, tx, panel.top() + 14., panel.right() - tx - 58., &pin_title, 20., Color::white(0.97));
        put(ui, tx, panel.top() + 40., panel.right() - 14. - tx, &format!("Your pinned playlist, {count} songs"), 11.5, Color::white(0.62));
        let change = rect(panel.right() - 96., panel.top() + 52., 78., 30.);
        let cr = pill(ui, "pin-change", change, "Change", false);
        let pr = rect(panel.right() - 60., panel.top() + 14., 42., 42.);
        let press = ui.interact(ui.make_id("pin-play"), pr, Sense::Click);
        pills(ui, &[(pr, press)]);
        let open_pin = ui.interact(ui.make_id("pin-open"), rect(panel.left() + 6., panel.top() + 6., panel.width() - 104., 86.), Sense::Click);
        let mut row_play: Option<usize> = None;
        let mut row_open: Option<usize> = None;
        if rows.is_empty() {
            let note = if desk.v.mobile.filter == 2 { "No podcasts in this playlist." } else if pin.is_none() { "Loading…" } else { "No songs here yet." };
            put(ui, panel.left() + 16., panel.top() + 96., panel.width() - 32., note, 13.5, Color::white(0.55));
        }
        let mut ry = panel.top() + 96.;
        let mut row_btns: Vec<(Rect, Response)> = Vec::new();
        for (n, (_, t)) in rows.iter().enumerate() {
            let r = rect(panel.left() + 8., ry, panel.width() - 16., 50.);
            if r.bottom() > panel.bottom() + 2. {
                break;
            }
            if r.intersects(&view) {
                let rr = ui.interact(ui.make_id(("pin-row", n)), r, Sense::Click);
                cover(desk, ui, rect(r.left() + 6., ry + 5., 40., 40.), &t.art, 10., Icon::Music);
                let cx = r.left() + 54.;
                let playing = desk.audio.now_playing.as_ref().is_some_and(|c| c.uri == t.uri);
                put(ui, cx, ry + 6., r.width() - 110., &t.title, 15., if playing { GREEN } else { Color::white(0.95) });
                put(ui, cx, ry + 25., r.width() - 110., &t.artist_names, 11.5, Color::white(0.58));
                let pr = rect(r.right() - 46., ry + 5., 40., 40.);
                let resp = ui.interact(ui.make_id(("pin-row-play", n)), pr, Sense::Click);
                row_btns.push((pr, resp));
                if rr.clicked() {
                    row_open = Some(n);
                }
                if resp.clicked() {
                    row_play = Some(n);
                }
            }
            ry += 54.;
        }
        pills(ui, &row_btns);
        if let Some(n) = row_play.or(row_open) {
            if let (Some((title, _, tracks, _)), Some(&(idx, _))) = (pin.as_ref(), rows.get(n)) {
                desk.play_index(title, pin_route.uri(), tracks, idx, ui.ctx.time);
            }
        }
        if cr.clicked() {
            desk.v.mobile.sheet = Sheet::Pinned;
            desk.ensure(&Route::library());
        }
        if press.clicked() {
            desk.play_route(ui.ctx, pin_route.clone());
        }
        if open_pin.clicked() {
            desk.go(pin_route.clone());
        }
    }
    bottom = panel.bottom() + 16.;
    if let Some(i) = played {
        if let Some(c) = cards.get(i) {
            match &c.play {
                ShortcutPlay::Route(r) => desk.play_route(ui.ctx, r.clone()),
                ShortcutPlay::Recent(item) => desk.play_played(ui.ctx, item),
                ShortcutPlay::List(title, uri, tracks, idx) => desk.play_index(title, uri, tracks, *idx, ui.ctx.time),
            }
        }
    }
    if let Some(r) = opened {
        desk.go(r);
    }
    if open_profile {
        desk.v.mobile.settings = true;
        desk.go(Route::Settings);
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (bottom - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

// ----- Search -----------------------------------------------------------------------------------

fn search(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect) {
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let scroll = desk.v.mobile.scroll;
    let keep = ui.clip;
    ui.clip = view;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    put(ui, mx, y, cw - 56., "Search", 30., Color::white(0.97));
    y += 44.;
    // The real search field: typing, Enter and links work as on every page.
    let field = rect(mx, y, cw, 50.);
    ui.clip = keep;
    ui.in_rect("mobile-search-box", field, |ui| {
        ui.clip = ui.clip.intersect(field);
        desk.v.search_rect = field;
        desk.search_box(ui, cw - 20., "Artists, songs, or podcasts");
    });
    ui.clip = view;
    y += 64.;
    let q = desk.v.query.trim().to_owned();
    let bottom;
    if q.is_empty() {
        put(ui, mx + 2., y, cw - 4., "Last played", 20., Color::white(0.96));
        y += 34.;
        let items: Vec<RecentItem> = desk.extra.played.iter().take(5).cloned().collect();
        if items.is_empty() {
            put(ui, mx + 2., y + 8., cw - 4., "Songs you play show up here.", 14., Color::white(0.55));
        }
        let mut btns: Vec<(Rect, Response)> = Vec::new();
        let mut play: Vec<usize> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let mut menus: Vec<RecentItem> = Vec::new();
        for (n, item) in items.iter().enumerate() {
            let r = rect(mx, y, cw, 64.);
            if r.bottom() > view.top() - 20. && r.top() < view.bottom() + 20. {
                let fallback = if item.kind == EntityKind::Artist { Icon::User } else { Icon::Music };
                cover(desk, ui, rect(r.left(), y + 7., 50., 50.), &item.art, 12., fallback);
                let cx = r.left() + 62.;
                put(ui, cx, y + 11., r.width() - 140., &item.title, 16.5, Color::white(0.96));
                put(ui, cx, y + 33., r.width() - 140., &item.subtitle, 12.5, Color::white(0.60));
                let pr = rect(r.right() - 78., y + 12., 42., 42.);
                let resp = ui.interact(ui.make_id(("last-play", n)), pr, Sense::Click);
                btns.push((pr, resp));
                play.push(n);
                let dots = icon_button(ui, ("last-dots", n), rect(r.right() - 34., y + 12., 34., 40.), Icon::Ellipsis, 19., Color::white(0.78));
                if dots.clicked() {
                    menus.push(item.clone());
                }
                if ui.interact(ui.make_id(("last-row", n)), rect(r.left(), y, r.width() - 118., 64.), Sense::Click).clicked() {
                    open.push(n);
                }
            }
            y += 66.;
        }
        pills(ui, &btns);
        for n in play {
            if let Some(it) = items.get(n) {
                desk.play_played(ui.ctx, it);
            }
        }
        for n in open {
            if let Some(it) = items.get(n) {
                match Route::link(&it.uri) {
                    Some(r) => desk.go(r),
                    None => desk.open(ui.ctx, &it.uri),
                }
            }
        }
        for it in menus {
            let m = desk.played_menu(&it);
            desk.popup(ui.ctx, m);
        }
        bottom = y;
    } else {
        let route = Route::Search(q.clone());
        let page = desk.pages.get(&route).cloned();
        enum RowKind {
            Track(Track),
            Card(String),
        }
        let mut rows: Vec<(String, String, ImageSet, EntityKind, RowKind)> = Vec::new();
        if let Some(Page::Search(s)) = page.as_deref() {
            if let Some(TopResult::Track(t)) = &s.top {
                rows.push((t.title.clone(), t.artist_names.clone(), t.art.clone(), EntityKind::Track, RowKind::Track(t.clone())));
            }
            for t in s.tracks.iter().take(6) {
                if rows.iter().any(|r| matches!(&r.4, RowKind::Track(x) if x.uri == t.uri)) {
                    continue;
                }
                rows.push((t.title.clone(), t.artist_names.clone(), t.art.clone(), EntityKind::Track, RowKind::Track(t.clone())));
            }
            for c in s.albums.iter().take(2).chain(s.artists.iter().take(2)).chain(s.playlists.iter().take(2)) {
                rows.push((c.title.clone(), c.subtitle.clone(), c.art.clone(), c.kind, RowKind::Card(c.uri.clone())));
            }
            if rows.is_empty() {
                put(ui, mx + 2., y + 8., cw - 4., "No results found.", 14., Color::white(0.55));
                y += 40.;
            }
        } else if desk.errors.contains_key(&route) {
            put(ui, mx + 2., y + 8., cw - 4., "Could not search right now.", 14., Color::white(0.55));
            y += 40.;
        } else {
            put(ui, mx + 2., y + 8., cw - 4., "Searching…", 14., Color::white(0.55));
            y += 40.;
        }
        let mut btns: Vec<(Rect, Response)> = Vec::new();
        let mut play: Vec<usize> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let mut menus: Vec<usize> = Vec::new();
        let mut open_now: Option<Route> = None;
        for (n, (title, sub, art, kind, what)) in rows.iter().enumerate() {
            let r = rect(mx, y, cw, 60.);
            if r.bottom() > view.top() - 20. && r.top() < view.bottom() + 20. {
                cover(desk, ui, rect(r.left(), y + 5., 48., 48.), art, 12., if *kind == EntityKind::Artist { Icon::User } else { Icon::Music });
                let cx = r.left() + 60.;
                put(ui, cx, y + 9., r.width() - 112., title, 16., Color::white(0.96));
                put(ui, cx, y + 31., r.width() - 112., sub, 12., Color::white(0.58));
                match what {
                    RowKind::Track(_) => {
                        let pr = rect(r.right() - 46., y + 9., 42., 42.);
                        let resp = ui.interact(ui.make_id(("search-play", n)), pr, Sense::Click);
                        btns.push((pr, resp));
                        play.push(n);
                        let dr = icon_button(ui, ("search-dots", n), rect(r.right() - 84., y + 9., 34., 42.), Icon::Ellipsis, 18., Color::white(0.72));
                        if dr.clicked() {
                            menus.push(n);
                        }
                        if ui.interact(ui.make_id(("search-row", n)), rect(r.left(), y, r.width() - 88., 60.), Sense::Click).clicked() {
                            open.push(n);
                        }
                    }
                    RowKind::Card(uri) => {
                        ui.painter().icon(vec2(r.right() - 22., r.center().y), 17., Icon::ChevronRight, Color::white(0.5));
                        if ui.interact(ui.make_id(("search-card", n)), r, Sense::Click).clicked() {
                            open_now = Some(Route::link(uri).unwrap_or_else(|| Route::Search(title.clone())));
                        }
                    }
                }
            }
            y += 62.;
        }
        pills(ui, &btns);
        for &n in play.iter().chain(open.iter()) {
            if let Some((_, _, _, _, RowKind::Track(t))) = rows.get(n) {
                desk.play_index(&t.title, "", std::slice::from_ref(t), 0, ui.ctx.time);
            }
        }
        for n in menus {
            if let Some((_, _, _, _, RowKind::Track(t))) = rows.get(n) {
                let m = Menu::track(t.clone(), None);
                desk.popup(ui.ctx, m);
            }
        }
        if let Some(r) = open_now {
            desk.go(r);
        }
        bottom = y;
    }
    ui.clip = keep;
    desk.v.mobile.scroll_h = (bottom - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

// ----- Library ----------------------------------------------------------------------------------

fn library(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect) {
    desk.ensure(&Route::library());
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let clip = ui.clip;
    ui.clip = view;
    let scroll = desk.v.mobile.scroll;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    put(ui, mx, y, cw - 150., "Library", 30., Color::white(0.97));
    let q = rect(l.w - mx - 92., y + 2., 44., 36.);
    let st = rect(l.w - mx - 44., y + 2., 44., 36.);
    if icon_button(ui, "lib-queue", q, Icon::Queue, 20., Color::white(0.9)).clicked() {
        desk.v.mobile.queue = true;
    }
    if icon_button(ui, "lib-settings", st, Icon::Gear, 20., Color::white(0.9)).clicked() {
        desk.v.mobile.settings = true;
        desk.go(Route::Settings);
    }
    y += 48.;
    let bottom;
    let items: Vec<LibraryItem> = match desk.pages.get(&Route::library()).map(AsRef::as_ref) {
        Some(Page::Library(lib)) => lib.items.clone(),
        _ => Vec::new(),
    };
    if items.is_empty() {
        put(ui, mx + 2., y + 10., cw - 4., "Your library is empty or still loading.", 14., Color::white(0.55));
    }
    let mut play_btns: Vec<(Rect, Response)> = Vec::new();
    let mut play_routes: Vec<Route> = Vec::new();
    let mut opened: Option<Route> = None;
    for (n, it) in items.iter().enumerate() {
        let r = rect(mx, y, cw, 62.);
        if r.bottom() < view.top() - 20. || r.top() > view.bottom() + 20. {
            y += 64.;
            continue;
        }
        let can_play = matches!(it.kind, LibraryKind::Playlist | LibraryKind::Album | LibraryKind::LikedSongs);
        let row = ui.interact(ui.make_id(("lib-row", n)), rect(r.left(), y, r.width() - if can_play { 56. } else { 0. }, 62.), Sense::Click);
        let round = it.kind == LibraryKind::Artist;
        cover(desk, ui, rect(r.left(), y + 6., 50., 50.), &it.art, if round { 25. } else { 12. }, match it.kind {
            LibraryKind::Artist => Icon::User,
            LibraryKind::Show | LibraryKind::Episode | LibraryKind::Audiobook => Icon::Mic,
            LibraryKind::LikedSongs => Icon::Heart,
            _ => Icon::Music,
        });
        put(ui, r.left() + 62., y + 9., r.width() - 112., &it.name, 16.5, Color::white(0.96));
        let sub = if it.subtitle.is_empty() {
            match it.kind {
                LibraryKind::LikedSongs => "Playlist".to_owned(),
                _ => format!("{:?}", it.kind),
            }
        } else {
            it.subtitle.clone()
        };
        put(ui, r.left() + 62., y + 31., r.width() - 112., &sub, 12., Color::white(0.58));
        if can_play {
            let pr = rect(r.right() - 48., y + 11., 40., 40.);
            let resp = ui.interact(ui.make_id(("lib-play", n)), pr, Sense::Click);
            play_btns.push((pr, resp));
            play_routes.push(Route::item(&it.uri));
        }
        if row.clicked() {
            opened = Some(Route::item(&it.uri));
        }
        y += 64.;
    }
    bottom = y;
    pills(ui, &play_btns);
    // Which button was pressed is read again from the responses after the paint.
    for (k, r) in play_btns.iter().enumerate() {
        if r.1.clicked() {
            if let Some(route) = play_routes.get(k) {
                desk.play_route(ui.ctx, route.clone());
            }
        }
    }
    if let Some(r) = opened {
        desk.go(r);
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (bottom - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

// ----- Files (Downloads) ------------------------------------------------------------------------

fn files(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect) {
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let clip = ui.clip;
    ui.clip = view;
    let scroll = desk.v.mobile.scroll;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    if icon_button(ui, "files-back", rect(mx, y, 40., 38.), Icon::ChevronLeft, 22., Color::white(0.92)).clicked() {
        desk.history_back();
    }
    put(ui, mx + 46., y, cw - 46., "Downloads", 28., Color::white(0.97));
    y += 46.;
    let tracks: Vec<Track> = match desk.pages.get(&Route::Files).map(AsRef::as_ref) {
        Some(Page::Files(ts)) => ts.clone(),
        _ => Vec::new(),
    };
    if tracks.is_empty() {
        put(ui, mx + 2., y + 10., cw - 4., "No downloads yet.", 14., Color::white(0.55));
        y += 44.;
    }
    let mut btns: Vec<(Rect, Response)> = Vec::new();
    let mut idxs: Vec<usize> = Vec::new();
    for (n, t) in tracks.iter().enumerate() {
        let r = rect(mx, y, cw, 56.);
        if r.bottom() > view.top() - 20. && r.top() < view.bottom() + 20. {
            cover(desk, ui, rect(r.left(), y + 5., 44., 44.), &t.art, 11., Icon::Music);
            put(ui, r.left() + 54., y + 8., r.width() - 108., &t.title, 15.5, Color::white(0.95));
            put(ui, r.left() + 54., y + 29., r.width() - 108., &t.artist_names, 11.5, Color::white(0.58));
            let pr = rect(r.right() - 44., y + 9., 40., 40.);
            let resp = ui.interact(ui.make_id(("file-play", n)), pr, Sense::Click);
            btns.push((pr, resp));
            idxs.push(n);
        }
        y += 58.;
    }
    pills(ui, &btns);
    for (k, (_, resp)) in btns.iter().enumerate() {
        if resp.clicked() {
            if let Some(&i) = idxs.get(k) {
                desk.play_index(&tr("Local Files"), LOCAL, &tracks, i, ui.ctx.time);
            }
        }
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (y - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

// ----- Album, playlist and the other lists ------------------------------------------------------

fn record(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect, page: &Page) {
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let clip = ui.clip;
    ui.clip = view;
    let scroll = desk.v.mobile.scroll;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    if icon_button(ui, "rec-back", rect(mx, y, 40., 38.), Icon::ChevronLeft, 22., Color::white(0.92)).clicked() {
        desk.history_back();
    }
    // The queue button sits on the other side of the head.
    if icon_button(ui, "rec-queue", rect(l.w - mx - 40., y, 40., 38.), Icon::Queue, 20., Color::white(0.88)).clicked() {
        desk.v.mobile.queue = true;
    }
    let (title, art, tracks, meta, uri, artist) = match page {
        Page::Album(a) => (
            a.title.clone(),
            a.art.clone(),
            a.tracks.clone(),
            {
                let kind = if a.album_type.is_empty() { "Album" } else { a.album_type.as_str() };
                let kind = match kind.to_ascii_lowercase().as_str() {
                    "album" => "Album".to_owned(),
                    "single" => "Single".to_owned(),
                    "ep" => "EP".to_owned(),
                    "compilation" => "Compilation".to_owned(),
                    other => other.to_owned(),
                };
                let mut parts = vec![kind];
                if !a.year.trim().is_empty() {
                    parts.push(a.year.trim().to_owned());
                }
                parts.push(format!("{} songs", a.tracks.len()));
                parts.join(" ")
            },
            a.uri.clone(),
            a.artist_names.clone(),
        ),
        Page::List(p) => (
            p.title.clone(),
            p.art.clone(),
            p.tracks.clone(),
            {
                let n = p.total_tracks.max(p.tracks.len() as u64);
                if p.owner.is_empty() { format!("Playlist · {n} songs") } else { format!("Playlist · {} · {n} songs", p.owner) }
            },
            p.uri.clone(),
            p.owner.clone(),
        ),
        Page::Track(t) => (t.title.clone(), t.art.clone(), vec![t.clone()], "Song".to_owned(), String::new(), t.artist_names.clone()),
        _ => return,
    };
    y += 46.;
    let side = (l.w * 0.52).min(230.);
    let cv = rect((l.w - side) * 0.5, y, side, side);
    if cv.bottom() > view.top() - 40. && cv.top() < view.bottom() + 40. {
        {
            let mut p = ui.painter();
            p.shadow(cv, 22., 22., Color::black(0.45));
        }
        cover(desk, ui, cv, &art, 22., Icon::Music);
    }
    y += side + 14.;
    put_c(ui, l.w * 0.5, y, cw - 8., &title, 26., Color::white(0.98));
    y += 34.;
    if !artist.is_empty() {
        put_c(ui, l.w * 0.5, y, cw - 8., &artist, 15., Color::white(0.72));
        y += 22.;
    }
    put_c(ui, l.w * 0.5, y, cw - 8., meta.trim(), 12., Color::white(0.55));
    y += 24.;
    // Play circle in green and the Shuffle pill.
    let row = rect(mx, y, cw, 58.);
    let play_r = Rect::from_center_size(vec2(l.w * 0.5 - 68., row.center().y), Vec2::splat(54.));
    let shuf_r = rect(play_r.right() + 18., row.center().y - 25., 120., 50.);
    let pr = ui.interact(ui.make_id("rec-play"), play_r, Sense::Click);
    let sr = ui.interact(ui.make_id("rec-shuffle"), shuf_r, Sense::Click);
    {
        let mut p = ui.painter();
        p.shadow(play_r, Corner::Capsule, 12., GREEN.fade(0.45));
        p.fill(play_r, Corner::Capsule, GREEN);
        p.icon(play_r.center() + vec2(1.5, 0.), 22., Icon::Play, Color::BLACK);
    }
    let mut sg = Glass::new(shuf_r, Corner::Capsule, Material::CLEAR);
    if desk.extra.mobile.glass_bars {
        ui.ctx.prepare_glass(ui.make_id("rec-shuffle-glass"), &mut sg, false);
        ui.painter().glass(&sg);
    } else {
        ui.painter().fill(shuf_r, Corner::Capsule, Color::white(0.14));
    }
    ui.painter().stroke(shuf_r.shrink(0.6), Corner::Capsule, 1.4, Color::white(0.85));
    ui.painter().icon(vec2(shuf_r.left() + 26., shuf_r.center().y), 17., Icon::Shuffle, Color::white(0.95));
    put_left_line(ui, shuf_r.left() + 40., shuf_r.center().y, shuf_r.width() - 46., "Shuffle", 14.5, Color::white(0.95));
    y += 70.;
    // A song page has no list to hand to the player: it starts its one song.
    let now = ui.ctx.time;
    if sr.clicked() {
        // Shuffle the list and start it.
        desk.set_shuffle_active(true);
    }
    if pr.clicked() || sr.clicked() {
        if uri.is_empty() {
            desk.play_index(&title, &uri, &tracks, 0, now);
        } else {
            desk.play_route(ui.ctx, Route::item(&uri));
        }
    }
    // Track rows.
    let mut btns: Vec<(Rect, Response)> = Vec::new();
    let mut row_idxs: Vec<usize> = Vec::new();
    let mut dots: Vec<(Rect, Response)> = Vec::new();
    let mut dot_idxs: Vec<usize> = Vec::new();
    for (n, t) in tracks.iter().enumerate() {
        let r = rect(mx, y, cw, 54.);
        if r.bottom() > view.top() - 20. && r.top() < view.bottom() + 20. {
            let playing = desk.audio.now_playing.as_ref().is_some_and(|c| c.uri == t.uri);
            let col = if playing { GREEN } else { Color::white(0.95) };
            put_r(ui, r.left() + 26., y + 17., &format!("{}", n + 1), 15., if playing { GREEN } else { Color::white(0.5) });
            put(ui, r.left() + 34., y + 8., r.width() - 150., &t.title, 16., col);
            put(ui, r.left() + 34., y + 29., r.width() - 150., &t.artist_names, 11.5, Color::white(0.55));
            put_r(ui, r.right() - 98., y + 17., &hhmm(t.duration_ms), 12., Color::white(0.55));
            let p_r = rect(r.right() - 46., y + 7., 40., 40.);
            let resp = ui.interact(ui.make_id(("rec-track-play", n)), p_r, Sense::Click);
            btns.push((p_r, resp));
            row_idxs.push(n);
            let d_r = rect(r.right() - 88., y + 7., 36., 40.);
            let dr = icon_button(ui, ("rec-track-dots", n), d_r, Icon::Ellipsis, 18., Color::white(0.72));
            dots.push((d_r, dr));
            dot_idxs.push(n);
            let row_hit = ui.interact(ui.make_id(("rec-track-row", n)), rect(r.left(), y, r.width() - 96., 54.), Sense::Click);
            if row_hit.clicked() {
                desk.play_index(&title, &uri, &tracks, n, ui.ctx.time);
            }
        }
        y += 56.;
    }
    y += 6.;
    pills(ui, &btns);
    for (k, (_, resp)) in btns.iter().enumerate() {
        if resp.clicked() {
            if let Some(&i) = row_idxs.get(k) {
                desk.play_index(&title, &uri, &tracks, i, ui.ctx.time);
            }
        }
    }
    for (k, (_, resp)) in dots.iter().enumerate() {
        if resp.clicked() {
            if let Some(&i) = dot_idxs.get(k) {
                if let Some(t) = tracks.get(i) {
                    let m = Menu::track(t.clone(), None);
                    desk.popup(ui.ctx, m);
                }
            }
        }
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (y - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

/// Artists keep a short page of their own: picture, name and their most played songs.
fn artist(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect, page: &Page) {
    let Page::Artist(a) = page else { return };
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let clip = ui.clip;
    ui.clip = view;
    let scroll = desk.v.mobile.scroll;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    if icon_button(ui, "artist-back", rect(mx, y, 40., 38.), Icon::ChevronLeft, 22., Color::white(0.92)).clicked() {
        desk.history_back();
    }
    y += 46.;
    let side = (l.w * 0.48).min(210.);
    let cv = rect((l.w - side) * 0.5, y, side, side);
    if cv.bottom() > view.top() - 40. && cv.top() < view.bottom() + 40. {
        cover(desk, ui, cv, &a.art, side * 0.5, Icon::User);
    }
    y += side + 14.;
    put_c(ui, l.w * 0.5, y, cw - 8., &a.name, 26., Color::white(0.98));
    y += 36.;
    let tracks = a.top_tracks.clone();
    let uri = a.uri.clone();
    let name = a.name.clone();
    let mut btns: Vec<(Rect, Response)> = Vec::new();
    let mut idxs: Vec<usize> = Vec::new();
    for (n, t) in tracks.iter().enumerate().take(8) {
        let r = rect(mx, y, cw, 54.);
        if r.bottom() > view.top() - 20. && r.top() < view.bottom() + 20. {
            let playing = desk.audio.now_playing.as_ref().is_some_and(|c| c.uri == t.uri);
            cover(desk, ui, rect(r.left(), y + 6., 42., 42.), &t.art, 10., Icon::Music);
            put(ui, r.left() + 52., y + 8., r.width() - 110., &t.title, 15.5, if playing { GREEN } else { Color::white(0.95) });
            put(ui, r.left() + 52., y + 29., r.width() - 110., &t.artist_names, 11.5, Color::white(0.56));
            let p_r = rect(r.right() - 44., y + 7., 40., 40.);
            let resp = ui.interact(ui.make_id(("artist-play", n)), p_r, Sense::Click);
            btns.push((p_r, resp));
            idxs.push(n);
            if ui.interact(ui.make_id(("artist-row", n)), rect(r.left(), y, r.width() - 50., 54.), Sense::Click).clicked() {
                desk.play_index(&name, &uri, &tracks, n, ui.ctx.time);
            }
        }
        y += 56.;
    }
    y += 8.;
    pills(ui, &btns);
    for (k, (_, resp)) in btns.iter().enumerate() {
        if resp.clicked() {
            if let Some(&i) = idxs.get(k) {
                desk.play_index(&name, &uri, &tracks, i, ui.ctx.time);
            }
        }
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (y - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

// ----- Queue ------------------------------------------------------------------------------------

fn queue_screen(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect) {
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let clip = ui.clip;
    ui.clip = view;
    let scroll = desk.v.mobile.scroll;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    if icon_button(ui, "queue-back", rect(mx, y, 40., 38.), Icon::ChevronLeft, 22., Color::white(0.92)).clicked() {
        desk.v.mobile.queue = false;
    }
    put(ui, mx + 46., y, cw - 46., "Queue", 28., Color::white(0.97));
    y += 42.;
    let ctx_label = desk.audio.context_label.clone();
    let from = if ctx_label.is_empty() { "Library".to_owned() } else { ctx_label };
    put(ui, mx + 2., y, cw - 4., &format!("Playing from {from}"), 13., Color::white(0.60));
    y += 26.;
    // Shuffle, Repeat and Timer pills.
    let repeat = desk.audio.repeat;
    let rep_label = match repeat {
        RepeatMode::Off => "Repeat",
        RepeatMode::Context => "Repeat all",
        RepeatMode::Track => "Repeat one",
    };
    let sleep_label = match desk.sleep_status() {
        Some(s) => format!("Timer {s}"),
        None => "Timer".to_owned(),
    };
    let mut px = mx;
    let mut acts: Vec<u8> = Vec::new();
    for (i, (label, on, icon)) in [
        ("Shuffle".to_owned(), desk.audio.shuffle, Icon::Shuffle),
        (rep_label.to_owned(), repeat != RepeatMode::Off, if repeat == RepeatMode::Track { Icon::RepeatOne } else { Icon::Repeat }),
        (sleep_label, desk.v.sleep.is_some(), Icon::Clock),
    ]
    .iter()
    .enumerate()
    {
        let w = ui.ctx.measure(label, 13.5, Weight::Regular).x + 54.;
        let r = rect(px, y, w, 38.);
        let res = ui.interact(ui.make_id(("queue-pill", i)), r, Sense::Click);
        let mut p = ui.painter();
        p.fill(r, Corner::Capsule, if *on { GREEN.fade(0.22) } else { Color::white(0.11) });
        p.stroke(r, Corner::Capsule, 1.2, if *on { GREEN.fade(0.85) } else { Color::white(0.22) });
        p.icon(vec2(r.left() + 20., r.center().y), 15., *icon, if *on { GREEN } else { Color::white(0.85) });
        drop(p);
        put_left_line(ui, r.left() + 34., r.center().y, r.width() - 40., label, 13.5, Color::white(0.92));
        if res.clicked() {
            acts.push(i as u8);
        }
        px += w + 8.;
    }
    y += 52.;
    for a in acts {
        match a {
            0 => {
                desk.toggle_shuffle_active();
                ui.ctx.request_repaint();
            }
            1 => {
                desk.cycle_repeat_active();
                ui.ctx.request_repaint();
            }
            _ => desk.v.mobile.sheet = Sheet::Sleep,
        }
    }
    put(ui, mx + 2., y, cw - 4., "Now playing", 13.5, Color::white(0.55));
    y += 22.;
    let np = desk.audio.now_playing.clone();
    let mut row_btns: Vec<(Rect, Response)> = Vec::new();
    let mut row_idx: Vec<usize> = Vec::new();
    if let Some(t) = &np {
        let r = rect(mx, y, cw, 66.);
        cover(desk, ui, rect(r.left(), y + 7., 52., 52.), &t.art, 13., Icon::Music);
        put(ui, r.left() + 62., y + 10., r.width() - 130., &t.title, 17., GREEN);
        put(ui, r.left() + 62., y + 32., r.width() - 130., &t.artist_names, 12.5, Color::white(0.62));
        let pr = rect(r.right() - 48., y + 11., 42., 42.);
        let resp = ui.interact(ui.make_id("queue-pause"), pr, Sense::Click);
        let playing = desk.audio.is_on();
        {
            let mut p = ui.painter();
            p.fill(pr, Corner::Capsule, Color::white(0.98));
            p.icon(pr.center(), 19., if playing { Icon::Pause } else { Icon::Play }, Color::BLACK);
        }
        let open = ui.interact(ui.make_id("queue-open"), rect(r.left(), y, r.width() - 56., 66.), Sense::Click);
        if open.clicked() {
            desk.v.mobile.player = true;
        }
        if resp.clicked() {
            desk.toggle();
        }
    } else {
        put(ui, mx + 2., y + 8., cw - 4., "Nothing is playing.", 14., Color::white(0.55));
    }
    y += 76.;
    put(ui, mx + 2., y, cw - 4., "Next up", 19., Color::white(0.96));
    y += 30.;
    let upcoming = desk.audio.upcoming.clone();
    let mut dots: Vec<Response> = Vec::new();
    let mut dot_idx: Vec<usize> = Vec::new();
    if upcoming.is_empty() {
        put(ui, mx + 2., y + 6., cw - 4., "Nothing else is in the queue.", 13.5, Color::white(0.55));
        y += 36.;
    }
    for (n, item) in upcoming.iter().enumerate() {
        let t = &item.track;
        let r = rect(mx, y, cw, 56.);
        if r.bottom() > view.top() - 20. && r.top() < view.bottom() + 20. {
            cover(desk, ui, rect(r.left(), y + 6., 44., 44.), &t.art, 11., Icon::Music);
            put(ui, r.left() + 54., y + 8., r.width() - 140., &t.title, 15.5, Color::white(0.95));
            put(ui, r.left() + 54., y + 29., r.width() - 140., &t.artist_names, 11.5, Color::white(0.56));
            let p_r = rect(r.right() - 80., y + 8., 40., 40.);
            let resp = ui.interact(ui.make_id(("queue-next-play", n)), p_r, Sense::Click);
            row_btns.push((p_r, resp));
            row_idx.push(n);
            let dr = icon_button(ui, ("queue-next-dots", n), rect(r.right() - 38., y + 8., 36., 40.), Icon::Ellipsis, 18., Color::white(0.72));
            dots.push(dr);
            dot_idx.push(n);
            if ui.interact(ui.make_id(("queue-next-row", n)), rect(r.left(), y, r.width() - 88., 56.), Sense::Click).clicked() {
                desk.play_next_up(ui.ctx, n);
            }
        }
        y += 58.;
    }
    y += 8.;
    pills(ui, &row_btns);
    for (k, (_, resp)) in row_btns.iter().enumerate() {
        if resp.clicked() {
            if let Some(&i) = row_idx.get(k) {
                desk.play_next_up(ui.ctx, i);
            }
        }
    }
    for (k, resp) in dots.iter().enumerate() {
        if resp.clicked() {
            if let Some(&i) = dot_idx.get(k) {
                if let Some(item) = upcoming.get(i) {
                    let m = Menu::track(item.track.clone(), None);
                    desk.popup(ui.ctx, m);
                }
            }
        }
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (y - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

// ----- Settings ---------------------------------------------------------------------------------

fn card(ui: &mut Ui, a: Rect) {
    let mut p = ui.painter();
    p.fill(a, 22., Color::hex(0x1b1b20).fade(0.86));
    p.stroke(a.shrink(0.6), 22., 1.2, Color::white(0.10));
}

fn group_title(ui: &mut Ui, x: f32, y: f32, text: &str) -> f32 {
    put(ui, x + 4., y, 300., text, 13.5, Color::white(0.55));
    24.
}

fn settings_screen(desk: &mut Desk, ui: &mut Ui, l: &Lay, view: Rect) {
    scroll_input(ui, view, desk.v.mobile.scroll_h, &mut desk.v.mobile.scroll, &mut desk.v.mobile.flick);
    let clip = ui.clip;
    ui.clip = view;
    let scroll = desk.v.mobile.scroll;
    let mx = l.mx;
    let cw = l.w - 2. * mx;
    let mut y = view.top() + 4. - scroll;
    // Header with back.
    if icon_button(ui, "set-back", rect(mx, y, 40., 38.), Icon::ChevronLeft, 22., Color::white(0.92)).clicked() {
        desk.v.mobile.settings = false;
        if matches!(desk.route, Route::Settings) {
            desk.history_back();
            if matches!(desk.route, Route::Settings) {
                let r = match desk.v.mobile.tab {
                    Tab::Home => Route::home(),
                    Tab::Search => Route::Search(String::new()),
                    Tab::Library => Route::library(),
                };
                desk.go(r);
            }
        }
    }
    put(ui, mx + 46., y, cw - 46., "Settings", 28., Color::white(0.97));
    y += 52.;
    let mut changed = false;
    let mut open_sheet: Option<Sheet> = None;

    // ----- Playback and look
    y += group_title(ui, mx, y, "Playback and look");
    let c = rect(mx, y, cw, 3. * 56. + 8.);
    card(ui, c);
    let mut ry = c.top() + 4.;
    for (key, label, field) in [
        ("set-amoled", "AMOLED black when idle", 0u8),
        ("set-song-colour", "Song colour background", 1),
        ("set-glass-bars", "Liquid glass bars", 2),
    ] {
        let mut v = match field {
            0 => desk.extra.mobile.amoled_idle,
            1 => desk.extra.mobile.song_colour,
            _ => desk.extra.mobile.glass_bars,
        };
        if toggle(ui, key, rect(c.left() + 14., ry, c.width() - 28., 56.), label, &mut v, None) {
            match field {
                0 => desk.extra.mobile.amoled_idle = v,
                1 => desk.extra.mobile.song_colour = v,
                _ => desk.extra.mobile.glass_bars = v,
            }
            changed = true;
        }
        ry += 56.;
    }
    y = c.bottom() + 18.;

    // ----- Playlist shortcut
    y += group_title(ui, mx, y, "Playlist shortcut");
    let c = rect(mx, y, cw, 64.);
    card(ui, c);
    let pin_name = pinned_name(desk);
    let res = ui.interact(ui.make_id("set-pin"), rect(c.left() + 8., c.top() + 4., c.width() - 16., 56.), Sense::Click);
    put_left_line(ui, c.left() + 18., c.top() + 24., c.width() - 60., &pin_name, 16., Color::white(0.95));
    put(ui, c.left() + 18., c.top() + 40., c.width() - 60., "Pinned playlist", 11.5, Color::white(0.5));
    ui.painter().icon(vec2(c.right() - 28., c.center().y), 18., Icon::ChevronRight, Color::white(0.6));
    if res.clicked() {
        open_sheet = Some(Sheet::Pinned);
        desk.ensure(&Route::library());
    }
    y = c.bottom() + 18.;

    // ----- Glass bar
    y += group_title(ui, mx, y, "Glass bar");
    let c = rect(mx, y, cw, 7. * 58. + 8.);
    card(ui, c);
    let mut ry = c.top() + 4.;
    let mut pulse = desk.extra.mobile.pulse;
    if toggle(ui, "set-pulse", rect(c.left() + 14., ry, c.width() - 28., 58.), "Outline pulse", &mut pulse, Some("Breathing ring while music plays")) {
        desk.extra.mobile.pulse = pulse;
        changed = true;
    }
    ry += 58.;
    // Pulse colour: Auto from the song or Fixed.
    put_left_line(ui, c.left() + 22., ry + 29., c.width() - 150., "Pulse colour", 16., Color::white(0.95));
    let auto_r = rect(c.right() - 148., ry + 13., 64., 32.);
    let fixed_r = rect(c.right() - 78., ry + 13., 64., 32.);
    let fixed = desk.extra.mobile.pulse_fixed;
    if pill(ui, "set-pulse-auto", auto_r, "Auto", !fixed).clicked() && fixed {
        desk.extra.mobile.pulse_fixed = false;
        changed = true;
    }
    if pill(ui, "set-pulse-fixed", fixed_r, "Fixed", fixed).clicked() && !fixed {
        desk.extra.mobile.pulse_fixed = true;
        changed = true;
    }
    ry += 58.;
    // Custom pulse colour with a swatch.
    let res = ui.interact(ui.make_id("set-swatch"), rect(c.left() + 8., ry, c.width() - 16., 58.), Sense::Click);
    put_left_line(ui, c.left() + 22., ry + 29., c.width() - 120., "Custom pulse colour", 16., Color::white(0.95));
    let sw = Rect::from_center_size(vec2(c.right() - 44., ry + 29.), Vec2::splat(28.));
    ui.painter().fill(sw, Corner::Capsule, Color::hex(desk.extra.mobile.pulse_colour));
    ui.painter().stroke(sw.expand(2.), Corner::Capsule, 1.6, Color::white(0.55));
    if res.clicked() {
        open_sheet = Some(Sheet::Palette);
    }
    ry += 58.;
    let mut speed = desk.extra.mobile.pulse_speed;
    let speed_s = format!("{speed:.2}×");
    if slider(ui, "set-speed", rect(c.left() + 22., ry, c.width() - 44., 58.), "Pulse speed", &mut speed, 0.5..=2.0, 0.05, &speed_s) {
        desk.extra.mobile.pulse_speed = speed;
        changed = true;
    }
    ry += 58.;
    let mut bright = desk.extra.mobile.pulse_brightness;
    let bright_s = format!("{:.0}%", bright * 100.);
    if slider(ui, "set-bright", rect(c.left() + 22., ry, c.width() - 44., 58.), "Pulse brightness", &mut bright, 0.4..=1.4, 0.05, &bright_s) {
        desk.extra.mobile.pulse_brightness = bright;
        changed = true;
    }
    ry += 58.;
    let mut opacity = desk.extra.mobile.bar_opacity;
    let opacity_s = format!("{:.0}%", opacity * 100.);
    if slider(ui, "set-opacity", rect(c.left() + 22., ry, c.width() - 44., 58.), "Opacity", &mut opacity, 0.35..=1.0, 0.05, &opacity_s) {
        desk.extra.mobile.bar_opacity = opacity;
        changed = true;
    }
    ry += 58.;
    // Sleep timer.
    let res = ui.interact(ui.make_id("set-sleep"), rect(c.left() + 8., ry, c.width() - 16., 58.), Sense::Click);
    put_left_line(ui, c.left() + 22., ry + 29., c.width() - 160., "Sleep timer", 16., Color::white(0.95));
    let sleep_text = match desk.sleep_status() {
        Some(s) => format!("On · {s}"),
        None => "Off".to_owned(),
    };
    let sleep_l = ui.layout_text(&sleep_text, &TextStyle::new(13.5));
    ui.painter().text(vec2(c.right() - 44. - sleep_l.size.x, ry + 21.), &sleep_l, if desk.v.sleep.is_some() { GREEN } else { Color::white(0.62) });
    ui.painter().icon(vec2(c.right() - 28., ry + 29.), 18., Icon::ChevronRight, Color::white(0.6));
    if res.clicked() {
        open_sheet = Some(Sheet::Sleep);
    }
    y = c.bottom() + 18.;

    // ----- Performance
    y += group_title(ui, mx, y, "Performance");
    let c = rect(mx, y, cw, 3. * 56. + 8.);
    card(ui, c);
    let mut ry = c.top() + 4.;
    for (key, label, hint, field) in [
        ("set-hi", "High performance mode", "Full detail and up to 120 frames at the splash", 0u8),
        ("set-splash", "GPU shader splash", "Shader animation at start", 1),
        ("set-freeze", "Freeze when paused", "Nothing moves or repaints without playback", 2),
    ] {
        let mut v = match field {
            0 => desk.extra.mobile.high_performance,
            1 => desk.extra.mobile.gpu_splash,
            _ => desk.extra.mobile.freeze_paused,
        };
        if toggle(ui, key, rect(c.left() + 14., ry, c.width() - 28., 56.), label, &mut v, Some(hint)) {
            match field {
                0 => desk.extra.mobile.high_performance = v,
                1 => {
                    desk.extra.mobile.gpu_splash = v;
                    desk.v.mobile.splash_written = None;
                }
                _ => desk.extra.mobile.freeze_paused = v,
            }
            changed = true;
        }
        ry += 56.;
    }
    y = c.bottom() + 18.;

    // ----- Tab bar
    y += group_title(ui, mx, y, "Tab bar");
    let c = rect(mx, y, cw, 2. * 56. + 8.);
    card(ui, c);
    let mut ry = c.top() + 4.;
    let mut v = desk.extra.mobile.tab_labels;
    if toggle(ui, "set-tab-labels", rect(c.left() + 14., ry, c.width() - 28., 56.), "Tab labels", &mut v, None) {
        desk.extra.mobile.tab_labels = v;
        changed = true;
    }
    ry += 56.;
    let mut v = desk.extra.mobile.mini_player;
    if toggle(ui, "set-mini", rect(c.left() + 14., ry, c.width() - 28., 56.), "Show mini player", &mut v, None) {
        desk.extra.mobile.mini_player = v;
        changed = true;
    }
    y = c.bottom() + 18.;

    // ----- Audio
    y += group_title(ui, mx, y, "Audio");
    let c = rect(mx, y, cw, 58. + 2. * 56. + 8.);
    card(ui, c);
    let mut ry = c.top() + 4.;
    let old_gain = desk.extra.mobile.post_gain;
    let mut gain = old_gain;
    let gain_s = format!("{:.0}%", gain * 100.);
    if slider(ui, "set-gain", rect(c.left() + 22., ry, c.width() - 44., 58.), "Post gain", &mut gain, 0.25..=1.0, 0.05, &gain_s) {
        // The output level moves, and the volume the listener set stays the same.
        let base = pre_gain(desk.audio.volume, old_gain);
        desk.extra.mobile.post_gain = gain;
        desk.player.set_volume((base * gain).clamp(0., 1.));
        changed = true;
    }
    ry += 58.;
    let mut limiter = !desk.extra.no_normalize;
    if toggle(ui, "set-limiter", rect(c.left() + 14., ry, c.width() - 28., 56.), "Limiter", &mut limiter, Some("Even loudness and peak control")) {
        desk.extra.no_normalize = !limiter;
        desk.player.normalize(desk.extra.normalized());
        changed = true;
    }
    ry += 56.;
    let mut crossfade = desk.extra.mobile.crossfade;
    if toggle(ui, "set-crossfade", rect(c.left() + 14., ry, c.width() - 28., 56.), "Crossfade", &mut crossfade, None) {
        desk.extra.mobile.crossfade = crossfade;
        changed = true;
    }
    y = c.bottom() + 24.;

    if changed {
        desk.save();
        ui.ctx.request_repaint();
    }
    if let Some(s) = open_sheet {
        desk.v.mobile.sheet = s;
    }
    ui.clip = clip;
    desk.v.mobile.scroll_h = (y - view.top() + scroll).max(0.);
    let max = (desk.v.mobile.scroll_h - view.height()).max(0.);
    desk.v.mobile.scroll = desk.v.mobile.scroll.clamp(0., max);
}

fn pinned_name(desk: &Desk) -> String {
    let uri = pinned_now(desk);
    if uri == Route::item(LIKED).uri() {
        if let Some(Page::List(l)) = desk.pages.get(&Route::item(LIKED)).map(AsRef::as_ref) {
            return l.title.clone();
        }
        return "Liked Songs".to_owned();
    }
    if let Some(Page::Library(lib)) = desk.pages.get(&Route::library()).map(AsRef::as_ref) {
        if let Some(it) = lib.items.iter().find(|i| i.uri == uri) {
            return it.name.clone();
        }
    }
    if let Some(Page::List(l)) = desk.pages.get(&Route::item(&uri)).map(AsRef::as_ref) {
        return l.title.clone();
    }
    "Choose a playlist".to_owned()
}

// ----- Player -----------------------------------------------------------------------------------

fn player(desk: &mut Desk, ui: &mut Ui, l: &Lay) {
    let Some(t) = desk.audio.now_playing.clone() else { return };
    let s = l.s;
    let (w, h) = (s.width(), s.height());
    let mx = l.mx;
    let safe = chrome::insets(ui.ctx);
    let art_h = (h * 0.66).min(w + safe.top + 190.);
    // Full-bleed art from the top edge, no card, no frame.
    let art = rect(-2., -2., w + 4., art_h + 2.);
    cover(desk, ui, art, &t.art, 0., Icon::Music);
    // Fade into a dark wash of the song colours.
    let colour = t.color.or_else(|| desk.art.color(&t.art)).unwrap_or(0xFF9ED2);
    let c = glow_color(colour);
    let (hue, sat, _) = c.to_hsv();
    let wash_top = Color::from_hsv(hue, sat * 0.62, 0.20);
    let wash_bottom = Color::from_hsv(hue, sat * 0.5, 0.055);
    {
        let mut p = ui.painter();
        p.gradient(rect(0., art_h * 0.52, w, art_h * 0.48 + 2.), 0., wash_top.fade(0.), wash_top.fade(1.), vec2(0., 1.));
        p.gradient(rect(0., art_h, w, (h - art_h).max(1.)), 0., wash_top, wash_bottom, vec2(0., 1.));
    }
    // Title and artist over the lower art.
    let title_y = art_h - 108.;
    put_c(ui, w * 0.5, title_y, w - 2. * mx - 8., &t.title, 32., Color::white(0.99));
    put_c(ui, w * 0.5, title_y + 40., w - 2. * mx - 8., &t.artist_names, 17., Color::white(0.80));
    // Progress bar and times.
    let (pos, dur) = (desk.audio.position_ms, desk.audio.duration_ms.max(1));
    let track = rect(mx + 6., art_h + 14., w - 2. * mx - 12., 5.);
    let hit = track.expand2(vec2(8., 16.));
    let pr = ui.interact(ui.make_id("player-progress"), hit, Sense::Drag);
    let mut frac = (pos as f32 / dur as f32).clamp(0., 1.);
    if let Some(p) = pr.pointer.filter(|_| pr.held) {
        frac = ((p.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
    }
    if pr.clicked || pr.released {
        if let Some(p) = pr.pointer {
            let f = ((p.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
            desk.player.seek_ms((f * dur as f32) as u64);
        }
    }
    {
        let elapsed = (frac as f64 * dur as f64) as u64;
        put(ui, track.left(), track.bottom() + 10., 120., &hhmm(elapsed), 12.5, Color::white(0.74));
        let right_l = ui.layout_text(&hhmm_neg(dur.saturating_sub(elapsed)), &TextStyle::new(12.5));
        let mut p = ui.painter();
        p.fill(track, Corner::Capsule, Color::white(0.26));
        let kx = track.left() + frac * track.width();
        if kx > track.left() + 1. {
            p.fill(rect(track.left(), track.top(), kx - track.left(), track.height()), Corner::Capsule, Color::white(0.96));
        }
        p.fill(Rect::from_center_size(vec2(kx, track.center().y), Vec2::splat(14.)), Corner::Capsule, Color::white(0.99));
        p.text(vec2(track.right() - right_l.size.x, track.bottom() + 10.), &right_l, Color::white(0.74));
    }
    // Transport: dim previous, big white circle with black pause bars, white next.
    let cy = art_h + 124.;
    let prev_r = Rect::from_center_size(vec2(w * 0.5 - 108., cy), Vec2::splat(64.));
    let play_r = Rect::from_center_size(vec2(w * 0.5, cy), Vec2::splat(76.));
    let next_r = Rect::from_center_size(vec2(w * 0.5 + 108., cy), Vec2::splat(64.));
    let prev = ui.interact(ui.make_id("player-prev"), prev_r, Sense::Click);
    let play = ui.interact(ui.make_id("player-play"), play_r, Sense::Click);
    let next = ui.interact(ui.make_id("player-next"), next_r, Sense::Click);
    {
        let mut p = ui.painter();
        p.icon(prev_r.center(), 34., Icon::Backward, Color::white(0.46));
        p.shadow(play_r, Corner::Capsule, 16., Color::white(0.22));
        p.fill(play_r, Corner::Capsule, Color::white(0.98));
        let playing = desk.audio.is_on();
        if playing {
            for dx in [-8.5f32, 8.5] {
                p.fill(Rect::from_center_size(play_r.center() + vec2(dx, 0.), vec2(9., 28.)), 3., Color::BLACK);
            }
        } else {
            p.icon(play_r.center() + vec2(2.5, 0.), 30., Icon::Play, Color::BLACK);
        }
        p.icon(next_r.center(), 34., Icon::Forward, Color::white(0.96));
    }
    if prev.clicked() {
        desk.player.previous();
    }
    if play.clicked() {
        desk.toggle();
    }
    if next.clicked() {
        desk.player.next();
    }
    // Volume slider with small speakers on both ends.
    let vy = art_h + 196.;
    let low = rect(mx + 8., vy - 14., 30., 28.);
    let high = rect(w - mx - 38., vy - 14., 30., 28.);
    let vt = rect(low.right() + 6., vy - 2.5, high.left() - low.right() - 12., 5.);
    let gain = desk.extra.mobile.post_gain.clamp(0.05, 1.);
    let raw = if desk.remote_target().is_some() { (desk.audio.volume).clamp(0., 1.) } else { (desk.audio.volume / gain).clamp(0., 1.) };
    let vhit = vt.expand2(vec2(6., 16.));
    let vr = ui.interact(ui.make_id("player-volume"), vhit, Sense::Drag);
    let mut vf = raw;
    let mut set_vol: Option<f32> = None;
    if let Some(p) = vr.pointer.filter(|_| vr.held) {
        vf = ((p.x - vt.left()) / vt.width().max(1.)).clamp(0., 1.);
        set_vol = Some(vf);
    }
    if vr.clicked || vr.released {
        if let Some(p) = vr.pointer {
            vf = ((p.x - vt.left()) / vt.width().max(1.)).clamp(0., 1.);
            set_vol = Some(vf);
        }
    }
    if let Some(v) = set_vol {
        desk.set_volume_active(v);
    }
    {
        let mut p = ui.painter();
        p.icon(low.center(), 17., Icon::VolumeLow, Color::white(0.62));
        p.icon(high.center(), 18., Icon::Volume, Color::white(0.72));
        p.fill(vt, Corner::Capsule, Color::white(0.24));
        let kx = vt.left() + vf.clamp(0., 1.) * vt.width();
        if kx > vt.left() + 1. {
            p.fill(rect(vt.left(), vt.top(), kx - vt.left(), vt.height()), Corner::Capsule, Color::white(0.94));
        }
        p.fill(Rect::from_center_size(vec2(kx, vt.center().y), Vec2::splat(13.)), Corner::Capsule, Color::white(0.98));
    }
    // Bottom row: lyrics icon, device name centred, queue icon.
    let by = h - safe.floor().max(8.) - 46.;
    let lyrics = ui.interact(ui.make_id("player-lyrics"), rect(mx, by, 52., 44.), Sense::Click);
    let queue = ui.interact(ui.make_id("player-queue"), rect(w - mx - 52., by, 52., 44.), Sense::Click);
    {
        let mut p = ui.painter();
        p.icon(vec2(mx + 22., by + 22.), 22., Icon::Lyrics, Color::white(0.86));
        p.icon(vec2(w - mx - 22., by + 22.), 22., Icon::Queue, Color::white(0.86));
    }
    let device = device_name(desk);
    put_c(ui, w * 0.5, by + 12., w - 2. * mx - 120., &device, 14., Color::white(0.80));
    if lyrics.clicked() {
        let uri = t.uri.clone();
        desk.v.mobile.player = false;
        desk.go(Route::Lyrics(uri));
    }
    if queue.clicked() {
        desk.v.mobile.player = false;
        desk.v.mobile.queue = true;
    }
    // No mini player and no tab bar here: an edge swipe or Escape closes the player.
    if ui.ctx.input.key(Key::Escape) {
        desk.v.mobile.player = false;
    }
    // The progress moves only while a song plays, so only then does the screen ask for frames.
    if desk.audio.is_on() {
        ui.ctx.request_repaint_after(Duration::from_millis(if desk.extra.mobile.high_performance { 50 } else { 100 }));
    }
}

fn device_name(_desk: &Desk) -> String {
    #[cfg(target_os = "android")]
    {
        // The Kotlin shell writes the phone's name once; it is read once here too.
        static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        NAME.get_or_init(|| {
            let file = rustify_core::user_data::data_dir().join("device.txt");
            let stored = std::fs::read_to_string(file).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            stored
                .or_else(|| std::env::var("RUSTIFY_DEVICE_NAME").ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "This phone".to_owned())
        })
        .clone()
    }
    #[cfg(not(target_os = "android"))]
    {
        "This device".to_owned()
    }
}

#[cfg(all(test, feature = "lab"))]
mod lab_tests {
    use super::*;
    use rust_glass::input::Event as E;
    use rust_glass::paint::Painted;

    struct Rig {
        desk: Desk,
        ctx: Context,
        glow: ImageId,
        t: f64,
    }

    impl Rig {
        fn frame(&mut self, events: &[E]) {
            self.t += 1. / 60.;
            self.ctx.begin_frame(vec2(412., 915.), 3., self.t, events);
            self.desk.tick(&mut self.ctx);
            self.desk.shell(&mut self.ctx, self.glow);
            self.ctx.end_frame();
        }
        fn texts(&self) -> Vec<String> {
            self.ctx
                .marks()
                .iter()
                .filter_map(|m| match &m.what {
                    Painted::Text(s) => Some(s.to_string()),
                    _ => None,
                })
                .collect()
        }
        fn has(&self, s: &str) -> bool {
            self.texts().iter().any(|t| t == s)
        }
        fn click(&mut self, at: Vec2) {
            self.frame(&[E::PointerMoved(at)]);
            self.frame(&[E::PointerDown]);
            self.frame(&[E::PointerUp]);
            self.frame(&[]);
        }
        fn find(&self, s: &str) -> Option<Rect> {
            self.ctx.marks().iter().find_map(|m| match &m.what {
                Painted::Text(t) if &**t == s => Some(m.rect),
                _ => None,
            })
        }
        fn click_text(&mut self, s: &str) {
            let r = self.find(s).unwrap_or_else(|| panic!("no text {s:?} to click: {:?}", self.texts()));
            self.click(r.center());
        }
        async fn wait_for(&mut self, text: &str) {
            for _ in 0..800 {
                self.frame(&[]);
                if self.has(text) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(8)).await;
            }
            let t = self.texts();
            panic!("no text {text:?} on the screen; got {t:?}");
        }
    }

    /// Like the other lab walks, it is off by default: it sets process-wide fixture variables.
    /// Run it alone: `cargo test -p rustify --features lab -- --ignored mobile::lab_tests --test-threads=1`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "phone UI walk on the fixture; run with --ignored and --test-threads=1"]
    async fn the_phone_screens_paint_and_react() {
        // The variables are put back when the test ends (also on a panic), because other
        // tests of this binary share them. The data folder is left alone: other tests read it.
        struct Restore(Vec<(&'static str, Option<std::ffi::OsString>)>);
        impl Drop for Restore {
            fn drop(&mut self) {
                for (key, value) in self.0.drain(..) {
                    match value {
                        Some(v) => std::env::set_var(key, v),
                        None => std::env::remove_var(key),
                    }
                }
            }
        }
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cache = root.join("target/ui-lab/test-cache");
        let _ = std::fs::create_dir_all(&cache);
        let keys = ["RUSTIFY_FIXTURE", "RUSTIFY_CACHE", "SPOTIFY_ACCESS_TOKEN"];
        let _restore = Restore(keys.iter().map(|&k| (k, std::env::var_os(k))).collect());
        std::env::set_var("RUSTIFY_FIXTURE", root.join("target/ui-lab/fixture"));
        std::env::set_var("RUSTIFY_CACHE", &cache);
        std::env::set_var("SPOTIFY_ACCESS_TOKEN", "fixture");
        assert!(crate::lab::fixture::active());
        let mut ctx = Context::new();
        ctx.theme.dark = true;
        load_fonts(&mut ctx);
        fonts(&mut ctx, Skin::Glass);
        ctx.set_accessibility(true);
        let glow_img = glow(&mut ctx);
        let auth = AuthSession::from_default().await.expect("fixture session");
        let mut desk = Desk::new(auth);
        desk.v.restore = None;
        desk.news = None;
        desk.extra.skin = Some(Skin::Glass);
        desk.player.set_volume(0.);
        desk.extra.mobile.pinned = "spotify:playlist:m_kitchen".into();
        let mut rig = Rig { desk, ctx, glow: glow_img, t: 0. };
        rig.frame(&[]);

        // ----- Home
        rig.wait_for("Good evening").await;
        rig.wait_for("Kitchen radio").await;
        for want in ["All", "Music", "Podcasts", "Liked Songs", "Downloads", "Change", "Home", "Search", "Library", "Pinned playlist"] {
            assert!(rig.has(want), "Home misses {want:?}: {:?}", rig.texts());
        }
        assert!(rig.texts().iter().any(|t| t.starts_with("Your pinned playlist,")), "{:?}", rig.texts());

        // ----- Search tab
        let prefs = rig.desk.extra.mobile.clone();
        let l = lay(&rig.ctx, &prefs, true);
        let third = l.strip.width() / 3.;
        rig.click(vec2(l.strip.left() + 1.5 * third, l.strip.center().y));
        rig.wait_for("Last played").await;
        assert_eq!(rig.desk.v.mobile.tab, Tab::Search);
        assert!(matches!(rig.desk.route, Route::Search(ref q) if q.is_empty()));

        // ----- Library tab
        rig.click(vec2(l.strip.left() + 2.5 * third, l.strip.center().y));
        rig.wait_for("Rain on the window").await;
        assert_eq!(rig.desk.v.mobile.tab, Tab::Library);
        // A playlist opens on the album-style page: cover, title, Shuffle and numbered rows.
        rig.click_text("Kitchen radio");
        rig.wait_for("Shuffle").await;
        for want in ["Kitchen radio", "You", "Playlist · You · 34 songs", "Shuffle", "1"] {
            assert!(rig.has(want), "Playlist page misses {want:?}: {:?}", rig.texts());
        }
        assert!(rig.texts().iter().any(|t| t.chars().all(|c| c.is_ascii_digit()) && t != "1"), "numbered rows: {:?}", rig.texts());
        rig.desk.v.mobile.scroll = 5000.;
        rig.frame(&[]);
        rig.desk.v.mobile.scroll = 0.;
        rig.frame(&[]);
        // Back to the Library.
        rig.click(vec2(l.mx + 20., l.top + 4. + 19.));
        rig.wait_for("Rain on the window").await;
        assert!(matches!(rig.desk.route, Route::Library(_)), "{:?}", rig.desk.route);

        // ----- Settings, from the gear of the Library head
        rig.click(vec2(l.w - l.mx - 22., l.top + 4. + 2. + 18.));
        rig.wait_for("Playback and look").await;
        for want in [
            "Settings",
            "AMOLED black when idle",
            "Song colour background",
            "Liquid glass bars",
            "Playlist shortcut",
            "Pinned playlist",
            "Glass bar",
            "Outline pulse",
            "Pulse colour",
            "Auto",
            "Fixed",
            "Custom pulse colour",
            "Pulse speed",
            "Pulse brightness",
        ] {
            assert!(rig.has(want), "Settings misses {want:?}: {:?}", rig.texts());
        }
        // Scroll to the lower groups.
        rig.desk.v.mobile.scroll = 5000.;
        rig.frame(&[]);
        assert!(rig.desk.v.mobile.scroll > 500., "the settings scroll: {} of {}", rig.desk.v.mobile.scroll, rig.desk.v.mobile.scroll_h);
        for want in [
            "Performance",
            "High performance mode",
            "GPU shader splash",
            "Freeze when paused",
            "Tab bar",
            "Tab labels",
            "Show mini player",
            "Audio",
            "Post gain",
            "Limiter",
            "Crossfade",
        ] {
            assert!(rig.has(want), "Settings below misses {want:?}: {:?}", rig.texts());
        }
        rig.desk.v.mobile.scroll = 0.;
        rig.frame(&[]);
        // The first switch flips and is kept in the preferences.
        let amoled_before = rig.desk.extra.mobile.amoled_idle;
        rig.click_text("AMOLED black when idle");
        assert_ne!(rig.desk.extra.mobile.amoled_idle, amoled_before, "the first switch flips");
        let song_before = rig.desk.extra.mobile.song_colour;
        rig.click_text("Song colour background");
        assert_ne!(rig.desk.extra.mobile.song_colour, song_before);
        // The pinned playlist picker opens and lists the playlists.
        rig.click_text("Kitchen radio");
        rig.frame(&[]);
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::Pinned, "{:?}", rig.texts());
        assert!(rig.has("Pin a playlist"), "{:?}", rig.texts());
        // Pick another playlist from the sheet.
        rig.click_text("Rain on the window");
        rig.frame(&[]);
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::None);
        assert!(rig.desk.extra.mobile.pinned.ends_with("m_rain"), "{}", rig.desk.extra.mobile.pinned);
        // The pulse colour switches to Fixed, and the swatch sheet opens.
        rig.click_text("Fixed");
        assert!(rig.desk.extra.mobile.pulse_fixed);
        rig.click_text("Custom pulse colour");
        rig.frame(&[]);
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::Palette);
        rig.click_text("Pulse colour");
        // A tap on the scrim closes the sheet.
        rig.click(vec2(l.w * 0.5, 40.));
        rig.frame(&[]);
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::None);
        // Back to the Library tab.
        rig.click(vec2(l.mx + 20., l.top + 4. + 19.));
        rig.frame(&[]);
        assert!(!rig.desk.v.mobile.settings, "the back arrow leaves settings");

        // ----- Queue
        rig.desk.v.mobile.queue = true;
        rig.frame(&[]);
        for want in ["Queue", "Playing from Library", "Shuffle", "Repeat", "Timer", "Now playing", "Next up"] {
            assert!(rig.has(want), "Queue misses {want:?}: {:?}", rig.texts());
        }
        // The timer sheet lists the four lengths and refuses to arm while nothing plays.
        rig.click_text("Timer");
        rig.frame(&[]);
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::Sleep);
        for want in ["15 minutes", "30 minutes", "45 minutes", "60 minutes"] {
            assert!(rig.has(want), "Sleep sheet misses {want:?}: {:?}", rig.texts());
        }
        rig.click_text("15 minutes");
        rig.frame(&[]);
        assert!(rig.desk.v.sleep.is_none(), "no timer is armed while paused");
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::Sleep);
        rig.click(vec2(l.w * 0.5, 40.));
        rig.frame(&[]);
        assert_eq!(rig.desk.v.mobile.sheet, Sheet::None);
        rig.desk.v.mobile.queue = false;

        // ----- The full player, with a song that is 1:02 into 3:20.
        rig.desk.v.mobile.player = true;
        rig.desk.audio = Arc::new(PlayerState {
            now_playing: Some(Track { uri: "spotify:track:test".into(), title: "Illusionary Night".into(), artist_names: "Vera Lund".into(), duration_ms: 200_000, ..Default::default() }),
            duration_ms: 200_000,
            position_ms: 62_000,
            playing: true,
            paused: false,
            ..Default::default()
        });
        rig.t += 1. / 60.;
        rig.ctx.begin_frame(vec2(412., 915.), 3., rig.t, &[]);
        rig.desk.shell(&mut rig.ctx, rig.glow);
        let texts = rig.texts();
        rig.ctx.end_frame();
        for want in ["Illusionary Night", "Vera Lund", "1:02", "-2:18"] {
            assert!(texts.iter().any(|t| t == want), "Player misses {want:?}: {texts:?}");
        }
        // No mini player and no tab bar on the player.
        assert!(!texts.iter().any(|t| t == "Library" || t == "Home" || t == "Search"), "{texts:?}");
    }
}

// ----- tests ------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_breath_goes_from_035_to_095_every_24_seconds() {
        let lo = breath(0., 1.);
        let mid = breath(1.2, 1.);
        let hi = breath(2.4, 1.);
        assert!((lo - 0.35).abs() < 0.001, "{lo}");
        assert!((mid - 0.95).abs() < 0.001, "{mid}");
        assert!((hi - 0.35).abs() < 0.001, "{hi}");
        // Twice as fast is one breath every 1.2 seconds.
        assert!((breath(0.6, 2.) - 0.95).abs() < 0.001);
    }

    #[test]
    fn post_gain_is_not_saved_into_the_volume() {
        // A player at half the post gain keeps the volume the listener set when it is saved.
        for &(v, g) in &[(0.8f32, 0.5f32), (0.3, 0.25), (1.0, 1.0), (0.0, 0.4), (0.9, 0.35)] {
            let played = (v * g).clamp(0., 1.);
            assert!((pre_gain(played, g) - v).abs() < 1e-4, "{v} at gain {g}");
        }
        assert_eq!(pre_gain(0.5, 0.0), 1.0, "a zero gain never divides");
    }

    #[test]
    fn times_read_like_a_player() {
        assert_eq!(hhmm(62_000), "1:02");
        assert_eq!(hhmm_neg(138_000), "-2:18");
        assert_eq!(hhmm(0), "0:00");
    }

    #[test]
    fn the_defaults_of_the_phone_look_are_the_locked_ones() {
        let p = Prefs::default();
        assert!(p.amoled_idle && p.song_colour && p.glass_bars);
        assert!(p.pulse && !p.pulse_fixed && p.pulse_speed == 1.0 && p.pulse_brightness == 1.0);
        assert!(p.high_performance && p.gpu_splash && p.freeze_paused);
        assert!(p.tab_labels && p.mini_player && p.post_gain == 1.0 && !p.crossfade);
        // The limiter switch keeps using the loudness setting of the app, on by default.
        assert!(!Extras::default().no_normalize);
        // Old settings files load with all of them.
        let old: Extras = serde_json::from_str("{}").expect("empty settings");
        assert!(old.mobile.amoled_idle);
        let back: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.pinned, p.pinned);
        assert_eq!(back.pulse_colour, p.pulse_colour);
    }
}
