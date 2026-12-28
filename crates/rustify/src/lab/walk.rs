//! Scripted walks through the app: fixtures in, PNGs out. `LAB_OUT` names the folder.
//!
//! Widgets are found by their accessible name, so the scripts survive changes of layout, and
//! a control that loses its name fails them.
use super::*;
pub(crate) mod audit;
use crate::menus::Menu;
use rustify_player::{EqBlend, FilterBlend, VolumeBlend};
use fixture::{BAD_EMPTY, BAD_ENDLESS, BAD_FIELDS, BAD_HUGE, BAD_OFFLINE};
use rust_glass::{accessibility::{Node, Role}, headless::Headless, input::{Event as E, Modifiers}};

const NORMAL: (u32, u32) = (1340, 844);
const SMALL: (u32, u32) = (760, 540);
const WIDE: (u32, u32) = (1904, 1026);

/// The app, its glow, and the most zoom its window has room for.
struct Demo(Desk, ImageId, f32);
impl App for Demo {
    fn zoom(&self) -> f32 {
        zoom(self.0.extra.zoom).min(self.2)
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        ctx.text.set_locale(i18n::current().glyphs());
        self.0.pump_hotkeys(ctx);
        self.0.tick(ctx);
        self.0.shell(ctx, self.1);
        self.0.copy_debug_info(ctx, None, info);
        self.0.share(ctx, None);
    }
}
/// The mini player, in a window as small as that.
struct Small<'a>(&'a mut Desk, ImageId, bool);
impl App for Small<'_> {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.0.tick(ctx);
        self.0.mini_ui(ctx, self.1, self.2);
    }
}
/// The app with the playback it was given, which a tick would take from the player again.
struct Still<'a>(&'a mut Demo);
impl App for Still<'_> {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.0.0.shell(ctx, self.0.1);
    }
}
struct Walk {
    host: Headless,
    app: Demo,
    size: (u32, u32),
    out: PathBuf,
}
fn list(id: &str) -> Route {
    Route::item(&format!("spotify:playlist:{id}"))
}
impl Walk {
    async fn new(size: (u32, u32)) -> Self {
        Self::scaled(size, 1.).await
    }
    /// Walks count in points, so the interface is a little smaller there than in the app. This
    /// one is drawn with as many pixels per point as asked for.
    async fn scaled(size: (u32, u32), ppp: f32) -> Self {
        Self::hosted(size, Headless::new(size.0, size.1, ppp).expect("a GPU")).await
    }
    async fn hosted(size: (u32, u32), mut host: Headless) -> Self {
        std::env::set_var("SPOTIFY_ACCESS_TOKEN", "fixture");
        assert!(fixture::active(), "set RUSTIFY_FIXTURE, or this test would sign in for real");
        // The same look as `Rustify::setup`.
        host.ctx.theme.dark = true;
        host.ctx.theme.accent = ACCENT;
        host.ctx.theme.body_size = 15.;
        host.ctx.theme.scroll_bars = false;
        load_fonts(&mut host.ctx);
        fonts(&mut host.ctx, Skin::Spotify);
        host.ctx.set_accessibility(true);
        let mut desk = Desk::new(AuthSession::from_default().await.expect("fixture session"));
        desk.v.restore = None;
        desk.news = None;
        desk.player.set_volume(0.);
        let glow = glow(&mut host.ctx);
        let out = PathBuf::from(std::env::var("LAB_OUT").unwrap_or("target/ui-lab/shots".into()));
        std::fs::create_dir_all(&out).expect("output folder");
        let mut walk = Self { host, app: Demo(desk, glow, f32::MAX), size, out };
        walk.events(&[E::Focus(true)]);
        walk.wait().await;
        walk
    }
    /// A window with the second song of an album paused at 1:14.
    async fn playing(size: (u32, u32)) -> Self {
        let mut w = Self::new(size).await;
        w.play("water", 1, 74_000, true).await;
        w
    }
    fn desk(&mut self) -> &mut Desk {
        &mut self.app.0
    }
    fn desk_ref(&self) -> &Desk {
        &self.app.0
    }
    fn events(&mut self, events: &[E]) {
        self.host.step(&mut self.app, 1. / 60., events);
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.events(&[]);
        }
    }
    /// Steps until pages and covers have arrived and motion has settled.
    async fn wait(&mut self) {
        let start = Instant::now();
        loop {
            self.frames(3);
            tokio::time::sleep(Duration::from_millis(15)).await;
            let d = &self.app.0;
            let loading = d.loading.keys().any(|r| r.uri() != BAD_ENDLESS);
            if start.elapsed().as_millis() > 450 && !loading && d.art.idle() && !d.audio.audio_loading {
                break;
            }
            assert!(start.elapsed().as_secs() < 20, "still loading: {:?}", d.loading.keys());
        }
        self.host.settle(&mut self.app, 1.2);
    }
    async fn go(&mut self, r: Route) {
        self.app.0.go(r);
        self.wait().await;
    }
    /// Opens the tab with the settings of the theme.
    async fn adjust(&mut self) {
        self.app.0.adjust_theme();
        self.wait().await;
    }
    /// Plays a fixture album and freezes it at `ms`, so the seek line is the same on every run.
    async fn play(&mut self, album: &str, index: usize, ms: u64, paused: bool) {
        let r = Route::item(&format!("spotify:album:{album}"));
        self.app.0.ensure(&r);
        self.wait().await;
        let page = self.app.0.pages[&r].clone();
        let (label, uri, tracks) = page.playback().expect("a playable page");
        self.app.0.start(label, uri, tracks, index);
        self.wait().await;
        self.app.0.player.seek_ms(ms);
        self.wait().await;
        assert!(self.app.0.audio.now_playing.is_some(), "playback did not start: {:?}", self.app.0.audio.error);
        if paused {
            self.app.0.player.send(PlayerCommand::SetPaused(true));
            self.wait().await;
        }
    }
    fn node(&self, label: &str) -> Option<&Node> {
        self.host.ctx.access_nodes().iter().rev().find(|n| n.label == label && n.role != Role::Heading && self.host.ctx.screen.contains(n.rect.center()))
    }
    /// Center of the topmost widget with this accessible name. The player is drawn after the page.
    fn find(&self, label: &str) -> Option<Vec2> {
        self.node(label).map(|n| n.rect.center())
    }
    /// Center of the uppermost widget with this name.
    fn top(&self, label: &str) -> Vec2 {
        // What is scrolled out of view does not count.
        let all = self.host.ctx.access_nodes().iter().filter(|n| n.label == label && n.role != Role::Heading && n.rect.center().y > 0.);
        all.map(|n| n.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no widget named {label:?}"))
    }
    fn at(&mut self, p: Vec2) {
        self.events(&[E::PointerMoved(p)]);
    }
    fn press(&mut self, p: Vec2) {
        self.at(p);
        self.events(&[E::PointerDown]);
        self.events(&[E::PointerUp]);
    }
    fn right_press(&mut self, p: Vec2) {
        self.at(p);
        self.events(&[E::SecondaryDown]);
        self.frames(2);
    }
    fn click(&mut self, label: &str) {
        let p = self.find(label).unwrap_or_else(|| panic!("no widget named {label:?}"));
        self.press(p);
    }
    fn key(&mut self, key: Key, command: bool, shift: bool) {
        self.events(&[E::Modifiers(Modifiers { ctrl: command && !cfg!(target_os = "macos"), command, shift, ..Default::default() }), E::Key(key)]);
        self.events(&[E::Modifiers(Modifiers::default())]);
    }
    fn tap(&mut self, key: Key) {
        self.key(key, false, false)
    }
    /// Drags the edge of the library by `dx`, bit by bit like a hand does.
    async fn pull(&mut self, dx: f32) {
        let p = self.find("Library width").expect("an edge to drag");
        self.at(p);
        self.events(&[E::PointerDown]);
        for n in 1..=12 {
            self.at(p + vec2(dx * n as f32 / 12., 0.))
        }
        self.events(&[E::PointerUp]);
        self.wait().await;
    }
    /// The width of the page, as the line above it.
    fn page(&self) -> Rect {
        let [_, back, _, me, _] = self.app.0.v.floating;
        Rect { min: back.min, max: me.max }
    }
    /// Names in the library column, in reading order.
    fn shelf(&mut self) -> Vec<String> {
        let names: HashSet<String> = self.desk().library().iter().map(|i| i.name.clone()).collect();
        let (edge, player) = (self.desk().v.library_edge, self.desk().v.floating[0]);
        let mut out: Vec<_> = self.host.ctx.access_nodes().iter().filter(|n| n.rect.right() <= edge.right() && !player.contains(n.rect.center()) && names.contains(&n.label)).map(|n| (n.rect.top() as i32, n.rect.left() as i32, n.label.clone())).collect();
        out.sort();
        out.dedup();
        out.into_iter().map(|n| n.2).collect()
    }
    /// The edge of the page, where no slider takes the wheel.
    fn margin(&self) -> Vec2 {
        vec2(self.app.0.v.library_edge.right() + 14., 200.)
    }
    /// Scrolls the page until the control is `y` below the top of the window.
    async fn scroll_to(&mut self, label: &str, y: f32) {
        self.at(self.margin());
        // What is far below is not drawn yet.
        for _ in 0..20 {
            if self.host.ctx.access_nodes().iter().any(|n| n.label == label) {
                break;
            }
            self.events(&[E::Scroll(vec2(0., -300.))]);
            self.frames(30);
        }
        let nodes = self.host.ctx.access_nodes();
        let top = nodes.iter().rev().find(|n| n.label == label).unwrap_or_else(|| panic!("no widget named {label:?}")).rect.top();
        self.events(&[E::Scroll(vec2(0., y - top))]);
        self.wait().await;
        self.at(Vec2::ZERO);
        self.wait().await;
    }
    /// Scrolls the page back to its beginning.
    async fn scroll_up(&mut self) {
        self.at(self.margin());
        self.events(&[E::Scroll(vec2(0., 50_000.))]);
        self.wait().await;
        self.at(Vec2::ZERO);
        self.wait().await;
    }
    /// Name of what the keyboard is on.
    fn on(&self) -> String {
        let id = self.host.ctx.key_focus();
        self.host.ctx.access_nodes().iter().rev().find(|n| Some(n.id) == id).map(|n| n.label.clone()).unwrap_or_default()
    }
    fn text(&mut self, s: &str) {
        self.events(&[E::Text(s.into())]);
    }
    fn uri(&mut self) -> String {
        self.desk().route.uri().to_owned()
    }
    fn save(&self, name: &str) {
        let image = image::RgbaImage::from_raw(self.size.0, self.size.1, self.host.pixels()).expect("a full frame");
        image.save(self.out.join(format!("{name}.png"))).expect("a writable folder");
    }
    /// What is seen in this place, in every `step`th of so many frames, one next to the other. Returns
    /// how many of the pictures differ from the one before.
    fn strip(&mut self, name: &str, at: Rect, frames: usize, step: usize) -> usize {
        let k = self.size.0 as f32 / self.host.ctx.screen.width();
        let (x, y, w, h) = ((at.left() * k) as u32, (at.top() * k) as u32, (at.width() * k) as u32, (at.height() * k) as u32);
        let mut all: Vec<image::RgbaImage> = Vec::new();
        for n in 0..frames {
            self.frames(1);
            if n % step == 0 {
                let image = image::RgbaImage::from_raw(self.size.0, self.size.1, self.host.pixels()).expect("a full frame");
                all.push(image::imageops::crop_imm(&image, x, y, w, h).to_image());
            }
        }
        let row = 12;
        let mut out = image::RgbaImage::new((w + 4) * row, (h + 4) * (all.len() as u32).div_ceil(row));
        for (n, i) in all.iter().enumerate() {
            image::imageops::replace(&mut out, i, ((n as u32 % row) * (w + 4)) as i64, ((n as u32 / row) * (h + 4)) as i64)
        }
        out.save(self.out.join(format!("{name}.png"))).expect("a writable folder");
        all.windows(2).filter(|p| p[0] != p[1]).count()
    }
    /// Named rows that start left of `x` and react to the pointer at both their top and bottom
    /// edge, so a row that is cut off, or lies under the player, does not count.
    fn seen(&mut self, labels: &HashSet<String>, x: f32) -> usize {
        let nodes = self.host.ctx.access_nodes();
        let rows: HashMap<i32, Rect> = nodes
            .iter()
            .filter(|n| labels.contains(&n.label) && n.rect.left() < x && n.rect.height() > 30.)
            .map(|n| (n.rect.top() as i32, n.rect))
            .collect();
        let player = self.app.0.v.floating[0];
        rows.into_values()
            .filter(|r| !r.intersects(&player))
            .filter(|r| {
                [r.top() + 3., r.bottom() - 3.].into_iter().all(|y| {
                    self.at(vec2(r.left() + 20., y));
                    self.frames(2);
                    self.host.ctx.cursor == rust_glass::context::Cursor::Pointer
                })
            })
            .count()
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_page() {
    let mut w = Walk::new(NORMAL).await;
    w.save("00-idle");
    w.play("water", 1, 74_000, true).await;
    for (name, route) in [
        ("01-home", Route::home()),
        ("02-playlist", list("m_road")),
        ("03-album", Route::item("spotify:album:water")),
        ("04-artist", Route::item("spotify:artist:juno")),
        ("05-library", Route::library()),
        ("06-search", Route::Search("ода".into())),
        ("07-no-results", Route::Search("zzzz".into())),
        ("08-error", Route::item(BAD_OFFLINE)),
        ("09-loading", Route::item(BAD_ENDLESS)),
        ("10-empty", Route::item(BAD_EMPTY)),
        ("11-broken", Route::item(BAD_FIELDS)),
        ("12-show", Route::item("spotify:show:pod_city")),
        ("13-episode", Route::item("spotify:episode:pod_city0")),
        ("14-song", Route::item("spotify:track:arcade1")),
        ("15-browse", Route::Search(String::new())),
        ("15-genre", Route::Genre("spotify:genre:water".into())),
        ("16-recents", Route::Recents(0)),
        ("17-folder", Route::Library("spotify:user:mira:folder:trips".into())),
        ("18-listener", Route::User("spotify:user:loop".into())),
        ("19-files", Route::Files),
        ("20-settings", Route::Settings),
        ("21-no-category", Route::Home("audiobooks-chip".into())),
    ] {
        w.go(route).await;
        w.save(name);
        let mut ids = HashSet::new();
        let twice = w.host.ctx.access_nodes().iter().find(|n| !ids.insert(n.id)).map(|n| n.label.clone());
        assert!(twice.is_none(), "{name}: two widgets share the state of {twice:?}");
    }
    w.go(Route::home()).await;
    for (name, pane) in [("22-queue", Pane::Queue), ("23-lyrics", Pane::Lyrics), ("24-details", Pane::Details), ("25-devices", Pane::Connect), ("26-output", Pane::AudioOutput)] {
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(name);
    }
    w.desk().v.pane = Pane::None;
    w.play("harbor", 1, 74_000, true).await;
    w.save("27-light-cover");
    // Everything that can be pressed has a name for a screen reader.
    let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
    assert!(nameless.is_empty(), "controls without a name at {nameless:?}");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_language() {
    let mut w = Walk::playing(NORMAL).await;
    for language in i18n::Language::ALL {
        i18n::set(language);
        w.desk().extra.language = Some(language);
        let tag = format!("70-{:02}-{language:?}", language.index());
        for (name, route) in [("home", Route::home()), ("playlist", list("m_road")), ("album", Route::item("spotify:album:water")), ("settings", Route::Settings)] {
            w.go(route).await;
            w.save(&format!("{tag}-{name}"));
        }
        // The list opens at the language that is on.
        let name = language.native_name();
        w.click(name);
        w.wait().await;
        w.save(&format!("{tag}-picker"));
        let nodes = w.host.ctx.access_nodes();
        let items: Vec<_> = nodes.iter().filter(|n| n.role == Role::MenuItem).collect();
        let (first, last) = (items.first().unwrap().rect.top(), items.last().unwrap().rect.bottom());
        let on = items.iter().find(|n| n.label == name).unwrap_or_else(|| panic!("no {name} in the list")).rect;
        let button = nodes.iter().find(|n| n.role == Role::ComboBox && n.label == name).unwrap().rect;
        assert!((on.center().y - button.center().y).abs() < 260., "{name} is out of sight: {on:?}, {first} to {last}, {button:?}");
        w.tap(Key::Escape);
        w.wait().await;
    }
    i18n::set(i18n::Language::English);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_size() {
    let titles: HashSet<String> = fixture::all_tracks().into_iter().map(|t| t.title).collect();
    for (size, tag, rows) in [(SMALL, "small", 2), ((1000, 640), "medium", 4), (NORMAL, "normal", 9), (WIDE, "wide", 13), ((2560, 1400), "huge", 21)] {
        let mut w = Walk::playing(size).await;
        w.save(&format!("30-{tag}-home"));
        w.go(list("m_road")).await;
        let seen = w.seen(&titles, f32::MAX);
        assert!(seen >= rows, "{tag}: {seen} tracks are in view, {rows} have to be");
        w.at(Vec2::ZERO);
        w.save(&format!("31-{tag}-playlist"));
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
        w.save(&format!("32-{tag}-queue"));
        // Somebody else's playlist has the most buttons in its head.
        w.go(list("m_rain")).await;
        let more = w.node("More options").expect("the menu of the page").rect;
        assert!(more.right() <= size.0 as f32 - w.desk().look.side - w.desk().look.gap, "{tag}: the menu of the page is under the queue");
        w.save(&format!("39-{tag}-someones-playlist"));
        w.desk().v.pane = Pane::None;
        w.go(Route::item("spotify:artist:juno")).await;
        w.save(&format!("33-{tag}-artist"));
        w.go(Route::Search("vera".into())).await;
        w.save(&format!("34-{tag}-search"));
        w.go(Route::Settings).await;
        w.save(&format!("35-{tag}-settings"));
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("36-{tag}-stage"));
        w.tap(Key::Char('l'));
        w.wait().await;
        w.save(&format!("37-{tag}-stage-lyrics"));
        w.tap(Key::F(11));
        w.wait().await;
        w.save(&format!("38-{tag}-full-screen"));
        w.tap(Key::Escape);
        w.tap(Key::Escape);
        w.wait().await;
        assert!(!w.desk().v.expanded && !w.desk().v.fullscreen);
    }
}
/// Mix stands behind the three dots, and the order of a list does not lie on the arrow behind it,
/// however long its name is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn mix_stands_with_the_buttons() {
    use crate::i18n;
    for language in [i18n::Language::English, i18n::Language::Russian] {
        for (size, tag) in [(NORMAL, "sp"), (SMALL, "sp-small")] {
            let mut w = Walk::new(size).await;
            i18n::set(language);
            for (name, route) in [("liked", Route::item(LIKED)), ("own", list("m_road")), ("other", list("m_rain")), ("show", Route::item("spotify:show:pod_city"))] {
                w.go(route).await;
                w.wait().await;
                w.save(&format!("mix-row-{tag}-{name}-{language:?}"));
                let page = |w: &Walk, labels: [&str; 2]| w.host.ctx.access_nodes().iter().filter(|n| labels.contains(&n.label.as_str()) && n.rect.left() > 60.).map(|n| n.rect).collect::<Vec<_>>();
                if name != "show" {
                    let mix = page(&w, [i18n::tr("Mix"); 2]);
                    assert_eq!(mix.len(), 1, "{tag} {name}: {mix:?}");
                    let dots = page(&w, [i18n::tr("More options"); 2]);
                    let beside = dots.iter().any(|d| (d.center().y - mix[0].center().y).abs() < 1. && d.right() <= mix[0].left());
                    assert!(size != NORMAL || beside, "{tag} {name}: {mix:?} and {dots:?}");
                }
                let combos: Vec<Rect> = w.host.ctx.access_nodes().iter().filter(|n| matches!(n.role, rust_glass::accessibility::Role::ComboBox)).map(|n| n.rect).collect();
                let arrows = page(&w, [i18n::tr("Descending"), i18n::tr("Ascending")]);
                let mix = page(&w, [i18n::tr("Mix"); 2]);
                for c in &combos {
                    assert!(arrows.iter().chain(&mix).all(|a| !a.intersects(c)), "{tag} {name}: {c:?} lies on {arrows:?} or {mix:?}")
                }
            }
        }
    }
    i18n::set(i18n::Language::English);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn albums_can_mix_at_every_size() {
    i18n::set(i18n::Language::English);
    let album = "spotify:album:water";
    for (size, tag) in [(NORMAL, "spotify"), (SMALL, "small")] {
        let mut w = Walk::new(size).await;
        w.desk().extra.mixes.remove(album);
        w.go(Route::item(album)).await;
        w.click("Mix");
        w.wait().await;
        assert!(w.desk().mixes(album), "{tag}");
        assert!(!w.desk().mixes("spotify:playlist:m_road"), "{tag}");
        w.save(&format!("album-mix-{tag}"));
        if size == SMALL {
            w.at(vec2(size.0 as f32 * 0.6, 200.));
            w.events(&[E::Scroll(vec2(0., -240.))]);
            w.wait().await;
        }
        let transition = w.top("Transition: Auto");
        w.press(transition);
        w.wait().await;
        assert_eq!(w.desk().mixer.editor.as_ref().map(|e| e.list.as_str()), Some(album));
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn songs_are_mixed() {
    for (size, tag) in [(NORMAL, "sp"), (SMALL, "sp-small")] {
        let mut w = Walk::playing(size).await;
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        w.go(list("m_road")).await;
        w.click("Mix");
        w.wait().await;
        w.save(&format!("mix-40-{tag}-list"));
        if size == SMALL {
            w.at(vec2(size.0 as f32 * 0.6, 200.));
            w.events(&[E::Scroll(vec2(0., -240.))]);
            w.wait().await;
        }
        let first = w.top("Transition: Auto");
        w.press(first);
        w.wait().await;
        w.save(&format!("mix-41-{tag}-editor"));
        let current = |w: &mut Walk| w.desk().mixer.editor.as_ref().and_then(|e| e.draft);
        assert_eq!(current(&mut w), None);
        if size == SMALL {
            w.tap(Key::Escape);
            w.wait().await;
            w.desk().toggle_mix("spotify:playlist:m_road");
            w.wait().await;
            continue;
        }
        // The same word names an equalizer further down.
        let rise = w.top("Rise");
        w.press(rise);
        w.wait().await;
        let t = current(&mut w).unwrap_or_else(|| panic!("{tag}: a draft transition"));
        assert_eq!((t.volume, t.eq, t.filter, t.shift), (VolumeBlend::Overlap, EqBlend::BassSwap, FilterBlend::None, [0, 0]));
        w.click("Save");
        w.wait().await;
        let stored = |w: &mut Walk| w.desk().extra.mixes.get("spotify:playlist:m_road").and_then(|m| m.pairs.values().next().copied());
        assert_eq!(stored(&mut w).map(|t| (t.volume, t.eq, t.filter)), Some((VolumeBlend::Overlap, EqBlend::BassSwap, FilterBlend::None)), "{tag}");
        w.save(&format!("mix-43-{tag}-rise"));
        // A line that is pointed at can be changed, which its control says in the same color.
        let wave = w.host.ctx.access_nodes().iter().find(|n| n.role == Role::Slider && n.rect.height() > 40. && n.rect.width() > 100.).expect("a waveform").rect;
        let found = (0..wave.height() as u32).any(|y| {
            w.at(vec2(wave.center().x, wave.top() + y as f32));
            w.desk().mixer.editor.as_ref().is_some_and(|e| e.hover_curve.is_some())
        });
        assert!(found, "{tag}: no line in {wave:?}");
        w.frames(30);
        w.save(&format!("mix-45-{tag}-customise"));
        // The first song leaves four beats earlier, moved by keys instead of the hand.
        let song = match &w.desk().pages[&list("m_road")].playback().unwrap().2[0] {
            t => t.title.clone(),
        };
        let nodes = w.host.ctx.access_nodes();
        let lane = nodes
            .iter()
            .find(|n| n.role == rust_glass::accessibility::Role::Slider && n.label == song)
            .or_else(|| nodes.iter().find(|n| n.role == rust_glass::accessibility::Role::Slider && n.rect.height() > 40.))
            .expect("a waveform")
            .rect;
        // Beside the card: in the middle of it a press takes the curve of the volume.
        let lane = vec2(lane.left() + 20., lane.center().y);
        let before = w.desk().mixer.editor.as_ref().unwrap().songs.clone();
        let prior = w.desk().planned(before.each_ref(), Some(&t)).unwrap();
        // The wave follows the hand, and one undo takes that back.
        w.at(lane);
        w.events(&[E::PointerDown]);
        for n in 1..=8 {
            w.at(lane + vec2(n as f32 * 6., 0.));
        }
        w.events(&[E::PointerUp]);
        w.wait().await;
        let start = current(&mut w).and_then(|t| t.start_ms[0]);
        assert!(start.is_some_and(|ms| ms < prior.leave_ms), "{start:?} after {}", prior.leave_ms);
        w.key(Key::Char('z'), true, false);
        w.wait().await;
        assert_eq!(current(&mut w), Some(t));
        // The buttons between the two waves are above them.
        w.at(Vec2::ZERO);
        w.wait().await;
        w.click("Stop transition preview");
        w.wait().await;
        w.click("Play transition preview");
        w.wait().await;
        w.click("Length in bars");
        w.wait().await;
        w.click("4 bars");
        w.wait().await;
        assert_eq!(current(&mut w).map(|t| t.bars), Some(4));
        w.key(Key::Char('z'), true, false);
        w.wait().await;
        assert_eq!(current(&mut w), Some(t));
        w.press(lane);
        for _ in 0..4 {
            w.tap(Key::Left)
        }
        w.wait().await;
        let moved = current(&mut w).unwrap();
        let edited = w.desk().planned(before.each_ref(), Some(&moved)).unwrap();
        let grid = w.desk().grid(&before[0].uri).unwrap();
        let expected = if prior.bars > 0 {
            grid.beats.iter().rev().filter(|b| u64::from(b.0) < prior.leave_ms).nth(3).unwrap().0 as u64
        } else { prior.leave_ms - 4000 };
        assert_eq!(edited.leave_ms, expected);
        assert_eq!(edited.enter_ms, prior.enter_ms);
        assert_eq!(stored(&mut w), Some(t));
        // What the player opens takes the place of the editor, after a question.
        w.click("Queue");
        w.wait().await;
        assert!(w.desk().v.pane == Pane::None && w.desk().mixer.confirm.is_some());
        w.save(&format!("mix-44-{tag}-question"));
        w.click("Keep editing");
        w.wait().await;
        assert_eq!(current(&mut w), Some(moved));
        w.click("Save");
        w.wait().await;
        w.save(&format!("mix-42-{tag}-custom"));
        let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
        assert!(nameless.is_empty(), "{tag}: controls without a name at {nameless:?}");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.find("Transition: Custom").is_some() && w.desk().route == list("m_road"), "{tag}: only the panel closes");
        let custom = w.top("Transition: Custom");
        w.press(custom);
        w.wait().await;
        let auto = w.top("Auto");
        w.press(auto);
        w.wait().await;
        w.click("Save");
        w.wait().await;
        assert_eq!(w.desk().extra.mixes.get("spotify:playlist:m_road").and_then(|m| m.pairs.values().next().copied()), None, "{tag}: nothing is kept for an automatic transition");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.find("Transition: Auto").is_some());
        w.desk().toggle_mix("spotify:playlist:m_road");
        w.wait().await;
        assert!(w.find("Transition: Auto").is_none());
    }
}
/// The whole way: a list with Mix on, the tempos, the plan, and the player that follows it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_mix_plays_through() {
    let mut w = Walk::new(NORMAL).await;
    w.desk().extra.reduce = true;
    let route = list("m_road");
    w.go(route.clone()).await;
    let page = w.desk().pages[&route].clone();
    let (label, uri, tracks) = page.playback().expect("a playable page");
    w.desk().extra.mixes.remove(uri);
    w.desk().toggle_mix(uri);
    let short = rustify_core::mix::Transition { bars: 2, ..Default::default() };
    w.desk().extra.mixes.get_mut(uri).unwrap().pairs.insert(format!("{} {}", tracks[0].uri, tracks[1].uri), short);
    w.desk().start(label, uri, tracks, 0);
    w.wait().await;
    let (_, songs, blend) = w.desk().mixer.sent.clone().expect("the player knows how the first song ends");
    assert_eq!(songs, [tracks[0].uri.clone(), tracks[1].uri.clone()]);
    assert!(blend.length_ms > 3_000 && blend.length_ms < 4_500, "{blend:?}");
    w.desk().player.seek_ms(blend.leave_ms - 3_000);
    let (start, mut mixed) = (Instant::now(), false);
    loop {
        w.frames(1);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let a = w.desk().local.clone();
        mixed |= a.mixing;
        assert!(!a.audio_loading || !mixed, "the next song has to be there already");
        if a.now_playing.as_ref().is_some_and(|t| t.uri == tracks[1].uri) {
            assert!(mixed, "the songs were never heard together");
            // The incoming song becomes current as soon as it starts over the outgoing tail.
            assert!(a.position_ms.abs_diff(blend.enter_ms) < 400, "at {} instead of {}", a.position_ms, blend.enter_ms);
            break;
        }
        assert!(start.elapsed().as_secs() < 15, "still at {} of the first song, blend {blend:?}", a.position_ms);
    }
    // The bar has switched to B, yet the editor for A -> B must still change
    // the sounding overlap. A separate preview would pause the main clock.
    let before = w.desk().local.clone();
    w.press(w.top("Transition: Custom"));
    w.frames(2);
    w.click("Fade");
    assert_ne!(blend.eq, EqBlend::None);
    for (expected, discard) in [(EqBlend::None, false), (blend.eq, true)] {
        if discard {
            w.tap(Key::Escape);
            w.frames(2);
            w.click("Discard");
        }
        loop {
            w.frames(1);
            let a = w.desk().local.clone();
            assert!(start.elapsed().as_secs() < 15 && a.mixing && a.is_playing() && a.mix_preview.is_none(), "lost the live mix while setting {expected:?}");
            assert_eq!(a.playback_generation, before.playback_generation);
            assert_eq!(a.finished_serial, before.finished_serial);
            if a.mixing_from.as_ref().is_some_and(|(from, b)| from == &tracks[0].uri && b.eq == expected)
                && a.position_ms > before.position_ms {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        if !discard {
            w.save("mix-50-playing");
        }
    }
    assert_eq!(w.desk().chosen(uri, &tracks[0].uri, &tracks[1].uri), Some(short));
    w.wait().await;
    let next = w.desk().mixer.sent.clone().expect("and how the second one does").1;
    assert_eq!(next, [tracks[1].uri.clone(), tracks[2].uri.clone()]);
    // Whoever wants to fall asleep at the end of a song gets to hear that.
    w.desk().v.sleep = Some(SleepTimer::EndOfTrack { uri: tracks[1].uri.clone() });
    w.wait().await;
    assert!(w.desk().mixer.sent.is_none());
    w.desk().v.sleep = None;
    w.desk().player.set_repeat(RepeatMode::Context);
    w.desk().start(label, uri, tracks, tracks.len() - 1);
    w.wait().await;
    assert_eq!(w.desk().local.repeat, RepeatMode::Context);
    assert_eq!(w.desk().local.duration_ms, tracks.last().unwrap().duration_ms);
    assert!(w.desk().mixer.sent.is_none(), "repeat does not invent a transition back to the first row");
    w.desk().player.set_repeat(RepeatMode::Off);
    w.desk().toggle_mix(uri);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_version() {
    let mut w = Walk::playing(NORMAL).await;
    for (name, route) in [
        ("01-home", Route::home()),
        ("02-playlist", list("m_road")),
        ("03-album", Route::item("spotify:album:water")),
        ("04-artist", Route::item("spotify:artist:juno")),
        ("05-library", Route::library()),
        ("06-search", Route::Search("ода".into())),
        ("07-liked", Route::item(LIKED)),
        ("08-error", Route::item(BAD_OFFLINE)),
        ("10-empty", Route::item(BAD_EMPTY)),
        ("11-broken", Route::item(BAD_FIELDS)),
        ("12-show", Route::item("spotify:show:pod_city")),
        ("13-episode", Route::item("spotify:episode:pod_city0")),
        ("15-browse", Route::Search(String::new())),
        ("16-recents", Route::Recents(0)),
        ("18-listener", Route::User("spotify:user:loop".into())),
        ("20-settings", Route::Settings),
    ] {
        w.go(route).await;
        w.save(&format!("sp-{name}"));
        let mut ids = HashSet::new();
        let twice = w.host.ctx.access_nodes().iter().find(|n| !ids.insert(n.id)).map(|n| n.label.clone());
        assert!(twice.is_none(), "{name}: two widgets share the state of {twice:?}");
    }
    w.go(list("m_road")).await;
    for (name, pane) in [("22-queue", Pane::Queue), ("23-lyrics", Pane::Lyrics), ("24-details", Pane::Details), ("25-devices", Pane::Connect), ("26-output", Pane::AudioOutput)] {
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(&format!("sp-{name}"));
    }
    let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
    assert!(nameless.is_empty(), "controls without a name at {nameless:?}");
    // Opening a page closes the lyrics that lie over it.
    w.desk().v.pane = Pane::Lyrics;
    w.go(Route::home()).await;
    assert!(w.desk().v.pane == Pane::None);
}
/// The moods stand apart from the order above them, and the songs change with a transition.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn moods_turn_the_songs() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::item(LIKED)).await;
    w.wait().await;
    w.save("95-moods");
    let (sort, sad) = (w.node("Recently added").expect("the order").rect, w.node("Sad").expect("a mood").rect);
    assert!((10. ..18.).contains(&(sad.top() - sort.bottom())), "{sort:?} {sad:?}");
    let first = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Song options").map(|n| n.rect.top()).fold(f32::MAX, f32::min);
    let rows = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Song options").count();
    let rest = first(&w);
    assert!(rest > sad.bottom() + 16.);
    // The songs of before leave first, and the next ones come up from below.
    w.click("Sad");
    assert!(w.desk().v.list_old.is_some());
    w.strip("95-moods-turn", rect(sad.left() - 70., sad.top() - 10., 300., 260.), 10, 2);
    w.wait().await;
    w.save("95-moods-sad");
    assert!(w.desk().v.list_old.is_none() && (first(&w) - rest).abs() < 0.1 && rows(&w) > 0);
    w.click("Sad");
    w.wait().await;
    // Another visit begins without one.
    w.go(Route::home()).await;
    w.go(Route::item(LIKED)).await;
    assert!(w.desk().v.list_old.is_none());
    // The last ones do not lie under the button at the end.
    for (label, name) in [("Scroll right", "right"), ("Scroll left", "left")] {
        w.click(label);
        w.strip(&format!("95-moods-to-{name}"), rect(sad.left() - 70., sad.top() - 10., 500., 52.), 10, 3);
        w.wait().await;
        w.save(&format!("95-moods-scrolled-{name}"));
        assert!(w.find(label).is_none(), "{label}: it is at the end");
    }
    let combo = w.node("Recently added").expect("the order").rect.center();
    w.press(combo);
    w.wait().await;
    w.save("95-moods-order");
    w.click("Title");
    w.wait().await;
    w.save("95-moods-by-title");
    assert!(w.desk().v.list_old.is_none());
    // Without motion it is there at once.
    w.desk().extra.reduce = true;
    w.click("Sad");
    w.frames(2);
    assert!(w.desk().v.list_old.is_none());
    w.desk().extra.reduce = false;
}
/// The button goes from shuffle to Smart Shuffle and off again, and what that brings has a mark.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn smart_shuffle() {
    for (_, name) in Skin::ALL {
        let mut w = Walk::playing((1340, 844)).await;
        w.desk().flip(Pane::Queue);
        w.go(Route::home()).await;
        for (label, now) in [("Shuffle", (true, false)), ("Shuffle", (true, true)), ("Smart Shuffle", (false, false)), ("Shuffle", (true, false)), ("Shuffle", (true, true))] {
            w.click(label);
            w.wait().await;
            assert_eq!((w.desk().audio.shuffle, w.desk().audio.smart_shuffle), now, "{name}");
        }
        // Who does not want it has two steps again.
        w.go(Route::Settings).await;
        w.scroll_to("Auto-advance", 420.).await;
        w.save(&format!("smart-shuffle-setting-{}", name.replace(' ', "-").to_lowercase()));
        // The button of the player has the same name.
        let switch = w.top("Smart Shuffle");
        w.press(switch);
        w.wait().await;
        assert!(w.desk().extra.no_smart_shuffle && w.desk().audio.shuffle && !w.desk().audio.smart_shuffle, "{name}");
        for on in [false, true, false] {
            w.desk().toggle_shuffle_active();
            w.wait().await;
            assert_eq!((w.desk().audio.shuffle, w.desk().audio.smart_shuffle), (on, false), "{name}");
        }
        w.desk().extra.no_smart_shuffle = false;
        for _ in 0..2 {
            w.desk().toggle_shuffle_active();
            w.wait().await;
        }
        w.go(Route::home()).await;
        // There is no network that would bring any.
        let mut audio = (*w.desk().audio).clone();
        let playing = audio.now_playing.iter().map(|t| t.uri.clone());
        audio.suggested = Arc::new(playing.chain(audio.upcoming.iter().skip(1).step_by(4).map(|u| u.track.uri.clone())).collect());
        w.desk().audio = Arc::new(audio);
        w.host.step(&mut Still(&mut w.app), 1. / 60., &[]);
        w.save(&format!("smart-shuffle-{}", name.replace(' ', "-").to_lowercase()));
    }
}
/// All songs play equally loud unless the listener wants them as they were made.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn equally_loud() {
    for (_, name) in Skin::ALL {
        let mut w = Walk::playing((1340, 844)).await;
        w.go(Route::Settings).await;
        w.scroll_to("Normalize volume", 300.).await;
        w.save(&format!("equally-loud-{}", name.replace(' ', "-").to_lowercase()));
        assert_eq!(w.desk().extra.normalized(), Some(VolumeLevel::Normal));
        for (label, now) in [("Quiet", Some(VolumeLevel::Quiet)), ("Loud", Some(VolumeLevel::Loud)), ("Normalize volume", None)] {
            w.click(label);
            w.wait().await;
            assert_eq!(w.desk().extra.normalized(), now, "{name}");
        }
        assert!(w.find("Volume level").is_none() && w.find("Quiet").is_none());
        w.click("Normalize volume");
        w.wait().await;
        assert_eq!(w.desk().extra.normalized(), Some(VolumeLevel::Loud), "it comes back as it was");
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_sidebar() {
    // Pixels and points of a maximized window on a 2560 by 1440 screen.
    let mut w = Walk::scaled((2560, 1440), 1.112).await;
    w.host.ctx.theme.scroll_bars = true;
    w.play("water", 1, 74_000, true).await;
    w.go(list("m_road")).await;
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    w.save("sb-1-song");
    assert!(w.find("Share").is_none(), "the buttons wait for the pointer");
    let art = w.node("Show album art").or(w.node("About the artist")).expect("the artist").rect.center();
    w.at(art);
    w.frames(40);
    w.save("sb-2-song-hover");
    for name in ["Share", "Song options", "Hide Now Playing view", "Open queue", "Show all"] {
        assert!(w.find(name).is_some(), "{name} is missing");
    }
    w.events(&[E::Scroll(vec2(0., -2000.))]);
    w.wait().await;
    w.save("sb-3-song-end");
    // The panel fades from one view to the next.
    w.click("Open queue");
    w.frames(5);
    w.save("sb-4-switch");
    w.wait().await;
    w.save("sb-5-queue");
    let row = w.desk().audio.upcoming[1].track.title.clone();
    let row = w.find(&row).map(|p| vec2(2100., p.y)).unwrap_or(vec2(2100., 420.));
    w.at(row);
    w.frames(40);
    w.save("sb-6-queue-hover");
    w.click("Recently played");
    w.wait().await;
    w.save("sb-7-played");
    // Songs that played are made up. A pause does not list one again.
    for (song, playing) in [(0, true), (1, false), (1, true), (1, true), (0, true)] {
        let now_playing = Some(w.desk().audio.upcoming[song].track.clone());
        let before = w.desk().audio.clone();
        w.desk().audio = Arc::new(PlayerState { now_playing, playing, paused: false, ..(*before).clone() });
        w.desk().remember_played();
        w.desk().audio = before;
    }
    let titles: Vec<_> = w.desk().extra.played.iter().map(|p| p.title.clone()).collect();
    let next: Vec<_> = w.desk().audio.upcoming.iter().map(|u| u.track.title.clone()).collect();
    assert_eq!(titles[..3], [&*next[0], &*next[1], &*next[0]]);
    w.wait().await;
    w.save("sb-7-played-here");
    // Lyrics take the place of the page, and the panel closes at once.
    w.desk().v.pane = Pane::Lyrics;
    w.frames(2);
    assert!(w.find("Recently played").is_none() && w.find("Show Now Playing view").is_some());
    w.wait().await;
    w.save("sb-9-lyrics");
}
/// Lyrics with held and quick words, a pause, and lines that not everybody can read.
fn sung_page() -> Page {
    let line = |start_ms: u64, words: &str, cues: &[(usize, u64, u64)]| lyrics::LyricLine {
        start_ms,
        words: words.into(),
        syllables: cues.iter().map(|&(start, from, until)| lyrics::Syllable { start, start_ms: from, end_ms: Some(until) }).collect(),
        ..Default::default()
    };
    let lines = vec![
        line(6_000, "Every lamp along the harbour", &[(0, 6_000, 6_300), (6, 6_300, 7_500), (11, 7_600, 7_900), (17, 7_900, 8_050), (21, 8_050, 9_200)]),
        line(10_000, "春が来た　山に来た", &[(0, 10_000, 10_800), (3, 10_800, 11_000), (6, 11_000, 11_400), (9, 11_400, 12_000), (15, 12_600, 13_200), (18, 13_200, 13_400), (21, 13_400, 13_800), (24, 13_800, 14_600)]),
        line(15_000, "東京の大きい空を見上げて、もう一度だけ歌いたいと思った夜のこと", &[]),
        line(21_000, "꽃피는 산골", &[(0, 21_000, 21_600), (10, 21_700, 22_800)]),
        line(32_000, "And start again from two", &[]),
    ];
    Page::Lyrics(lyrics::Lyrics { sync_type: "SYLLABLE_SYNCED".into(), lines, provider_display_name: Some("Rustify fixtures".into()), ..Default::default() })
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_are_sung() {
    {
        let tag = "flat";
        let mut w = Walk::scaled((1700, 1060), 1.25).await;
        w.play("water", 1, 0, true).await;
        let uri = w.desk().audio.now_playing.as_ref().unwrap().uri.clone();
        w.desk().pages.insert(Route::Lyrics(uri.clone()), Arc::new(sung_page()));
        w.desk().extra.lyric_mode = LyricMode::Fill;
        (w.desk().extra.no_furigana, w.desk().extra.lyric_latin) = (false, false);
        w.desk().v.pane = Pane::Lyrics;
        w.desk().v.stage.mode = 1;
        w.wait().await;
        w.wait().await;
        let read = w.desk().v.readings[&uri].clone().expect("readings");
        assert_eq!(read[1].ruby.len(), 4);
        w.desk().player.seek_ms(12_900);
        w.wait().await;
        w.save(&format!("ly-{tag}-0-furigana"));
        w.click("Romanization");
        assert!(w.desk().extra.lyric_latin && !w.desk().extra.no_furigana);
        for (n, ms) in [2_500, 6_900, 8_600, 10_500, 12_900, 17_600, 22_100, 26_500, 33_000].into_iter().enumerate() {
            w.desk().player.seek_ms(ms);
            w.wait().await;
            w.save(&format!("ly-{tag}-{}-{ms}", n + 1));
        }
        w.click("Furigana");
        w.click("Romanization");
        w.wait().await;
        assert!(!w.desk().extra.lyric_latin && w.desk().extra.no_furigana);
        w.save(&format!("ly-{tag}-10-words-only"));
        w.desk().extra.no_furigana = false
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn podcast_order_can_be_chosen() {
    for (size, tag) in [(NORMAL, "spotify"), (SMALL, "spotify-small")] {
        let mut w = Walk::new(size).await;
        w.desk().extra.show_sort.clear();
        if let Ok(mut sorts) = w.desk().jobs.show_sort.lock() {
            sorts.clear();
        }
        let route = Route::item("spotify:show:pod_city");
        w.go(route.clone()).await;
        let names = |w: &mut Walk| match w.desk().pages.get(&route).map(|p| &**p) {
            Some(Page::Show(s, _)) => s.episodes.iter().map(|e| e.name.clone()).collect::<Vec<_>>(),
            _ => panic!("no show page"),
        };
        let oldest = names(&mut w);
        assert_eq!(oldest.len(), 6);
        assert_eq!(w.desk().episode_sort_for(route.uri()), EpisodeSort::Oldest);
        assert!(w.node("Oldest first").is_some(), "{tag}: no order control");
        w.save(&format!("podcast-01-{tag}-oldest"));
        w.click("Oldest first");
        w.wait().await;
        w.save(&format!("podcast-01-{tag}-menu"));
        w.click("Newest first");
        w.wait().await;
        let newest: Vec<_> = oldest.iter().rev().cloned().collect();
        assert_eq!(names(&mut w), newest);
        assert_eq!(w.desk().extra.show_sort.get(route.uri()), Some(&EpisodeSort::Newest));
        assert!(w.node("Newest first").is_some(), "{tag}: the chosen order is not shown");
        w.save(&format!("podcast-02-{tag}-newest"));
        // A fresh load of the page keeps the chosen order.
        w.go(Route::home()).await;
        w.desk().pages.remove(&route);
        w.go(route.clone()).await;
        assert_eq!(names(&mut w), newest);
        w.click("Newest first");
        w.wait().await;
        w.click("Oldest first");
        w.wait().await;
        assert_eq!(names(&mut w), oldest);
        assert_eq!(w.desk().episode_sort_for(route.uri()), EpisodeSort::Oldest);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_version_at_every_size() {
    let titles: HashSet<String> = fixture::all_tracks().into_iter().map(|t| t.title).collect();
    // The title bar of macOS leaves no room for a song in the smallest window.
    for (size, tag, rows) in [(SMALL, "small", !cfg!(target_os = "macos") as usize), ((1000, 640), "medium", 2), (WIDE, "wide", 7), ((2560, 1400), "huge", 14)] {
        let mut w = Walk::playing(size).await;
        w.wait().await;
        w.save(&format!("sp-30-{tag}-home"));
        w.go(list("m_late")).await;
        w.save(&format!("sp-31-{tag}-playlist"));
        let seen = w.seen(&titles, f32::MAX);
        assert!(seen >= rows, "{tag}: {seen} tracks are in view, {rows} have to be");
        w.at(Vec2::ZERO);
        w.desk().v.pane = Pane::Details;
        w.wait().await;
        w.save(&format!("sp-32-{tag}-now-playing"));
        // The buttons in the head of the page stand next to one another, not on top of each other.
        let nodes: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable()).map(|n| (n.label.clone(), n.rect)).collect();
        let first = nodes.iter().filter(|n| n.0 == "Shuffle").map(|n| n.1).min_by(|a, b| a.top().total_cmp(&b.top())).expect("a button to shuffle");
        let line: Vec<_> = nodes.iter().filter(|(_, r)| (first.left()..first.left() + 400.).contains(&r.left()) && (first.top()..first.bottom()).contains(&r.center().y) && r.height() < 60.).collect();
        for (n, a) in line.iter().enumerate() {
            for b in &line[n + 1..] {
                assert!(a.1.right() <= b.1.left() + 1. || b.1.right() <= a.1.left() + 1., "{tag}: {a:?} and {b:?}");
            }
        }
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        w.save(&format!("sp-33-{tag}-lyrics"));
        w.desk().v.pane = Pane::None;
        w.go(Route::Settings).await;
        w.save(&format!("sp-34-{tag}-settings"));
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("sp-35-{tag}-stage"));
        w.tap(Key::Char('l'));
        w.wait().await;
        w.save(&format!("sp-36-{tag}-stage-lyrics"));
        let screen = w.host.ctx.screen;
        let outside: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && !screen.expand(1.).contains(n.rect.max) && n.rect.top() < screen.bottom() && n.rect.right() > screen.right() + 1.).map(|n| n.label.clone()).collect();
        assert!(outside.is_empty(), "{tag}: {outside:?} are cut off");
    }
}
/// The song closes to a strip at the edge of the window, looks out of it under the pointer, comes
/// back with a press, and is as wide as it is pulled.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_song_closes_to_a_strip() {
    let mut w = Walk::scaled((2560, 1440), 1.112).await;
    w.host.ctx.theme.scroll_bars = true;
    w.play("water", 1, 74_000, true).await;
    w.go(list("m_road")).await;
    let screen = w.host.ctx.screen;
    let show = "Show Now Playing view";
    let strip = w.node(show).expect("the strip").rect;
    assert!((strip.width() - sidebar::STRIP).abs() < 0.5 && strip.right() == screen.right(), "{strip:?}");
    assert!(w.find("Song details").is_none(), "the bar has no button for it");
    w.save("np-1-strip");
    w.at(strip.center());
    w.frames(60);
    let peek = w.node(show).unwrap().rect;
    assert!((peek.width() - sidebar::PEEK).abs() < 0.5, "{peek:?}");
    w.save("np-2-peek");
    w.events(&[E::PointerDown]);
    w.events(&[E::PointerUp]);
    w.frames(5);
    assert!(w.desk().v.pane == Pane::Details);
    w.save("np-3-opening");
    w.frames(40);
    w.save("np-4-open");
    assert!(w.find(show).is_none());
    let edge = w.node("Panel width").expect("an edge to pull").rect.center();
    let usual = w.desk().side_width();
    w.at(edge);
    w.events(&[E::PointerDown]);
    w.at(edge + vec2(60., 0.));
    w.frames(3);
    assert!((w.desk().side_width() - (usual - 60.)).abs() < 1.5, "it follows the pointer: {}", w.desk().side_width());
    w.at(edge + vec2(300., 0.));
    w.frames(3);
    w.events(&[E::PointerUp]);
    w.wait().await;
    w.save("np-5-narrow");
    assert!(w.desk().side_width() > 250. && w.desk().side_width() < 254.);
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("np-6-narrow-queue");
    w.desk().v.pane = Pane::Connect;
    w.wait().await;
    w.save("np-7-narrow-devices");
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    let edge = w.node("Panel width").expect("an edge to pull").rect;
    w.at(vec2(edge.right() + 100., edge.top() + 28.));
    w.frames(40);
    w.click("Hide Now Playing view");
    w.frames(1);
    assert!(w.desk().v.pane == Pane::None && w.find(show).is_some(), "it is gone at once");
    // Without a song there is nothing to show.
    w.desk().extra.side_width = 0.;
    w.click("More controls");
    w.wait().await;
    assert!(w.find("Song details").is_none() && w.find("Devices").is_some());
    w.save("np-8-menu");
}
/// The page keeps its smallest width next to a wide library and the open panel.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_page_keeps_its_width_between_two_panels() {
    for width in [1140, 1200, 1340] {
        let mut w = Walk::playing((width, 844)).await;
        w.desk().extra.library_width = 700.;
        w.desk().v.library_open = true;
        w.desk().v.pane = Pane::Details;
        w.wait().await;
        let library = w.desk().v.library_edge;
        let panel = w.node("Panel width").expect("the edge of the panel").rect;
        w.save(&format!("np-9-{width}-between"));
        assert!(!w.desk().v.rail && library.left() >= 279.);
        assert!((panel.left() - library.right() - shell::PAGE_MIN).abs() < 1.5, "{width}: {library:?} {panel:?}");
    }
}
/// The Spotify bar shows the tempo and key right after the song, and leaves no gap without one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_bar_tempo() {
    for (size, fits) in [(NORMAL, true), (SMALL, true), ((520, 480), false)] {
        let tag = format!("{}x{}", size.0, size.1);
        let mut w = Walk::playing(size).await;
        w.wait().await;
        let song = w.desk().audio.now_playing.clone().expect("a song");
        let tempo = w.desk().tempo(&song.uri).cloned().expect("the bar asked for the tempo");
        let label = format!("{:.0} BPM, {} {}", tempo.bpm, tr("Key"), tempo.key);
        let screen = w.host.ctx.screen;
        let on_bar = |r: Rect| r.top() >= screen.bottom() - 81. && r.bottom() <= screen.bottom() + 1.;
        let node = |s: &str| w.host.ctx.access_nodes().iter().rev().find(|n| n.label == s && on_bar(n.rect)).map(|n| n.rect);
        let tempo_a = node(&label);
        if !fits {
            assert!(tempo_a.is_none(), "{tag}: no room for the tempo: {tempo_a:?}");
            assert!(node(&song.title).is_some(), "{tag}: the song is still there");
            w.save(&format!("sp-bar-{tag}-narrow"));
            continue;
        }
        let tempo_a = tempo_a.unwrap_or_else(|| panic!("{tag}: the bar shows {label:?}"));
        let title_a = node(&song.title).unwrap_or_else(|| panic!("{tag}: the song title"));
        let seek = node("Seek").unwrap_or_else(|| panic!("{tag}: the seek line"));
        assert!((tempo_a.left() - title_a.right() - 16.).abs() < 1., "{tag}: tempo follows the text: {title_a:?} {tempo_a:?}");
        assert!(on_bar(tempo_a), "{tag}: tempo lies in the bar: {tempo_a:?}");
        assert!(tempo_a.right() < seek.left(), "{tag}: the timeline stays clear: {tempo_a:?} {seek:?}");
        let heart = ["Add to Liked Songs", "Remove from Liked Songs"].into_iter().find_map(node);
        if size == NORMAL {
            let heart = heart.unwrap_or_else(|| panic!("{tag}: the like button fits after the tempo"));
            assert!((heart.left() - tempo_a.right() - 8.).abs() < 1., "{tag}: {heart:?} follows {tempo_a:?}");
        } else {
            assert!(heart.is_none(), "{tag}: the like button gives way in a small window");
        }
        w.save(&format!("sp-bar-{tag}"));
    }
    let mut w = Walk::playing(SMALL).await;
    w.wait().await;
    let song = w.desk().audio.now_playing.clone().expect("a song");
    let tempo = w.desk().tempo(&song.uri).cloned().expect("tempo");
    let label = format!("{:.0} BPM, {} {}", tempo.bpm, tr("Key"), tempo.key);
    play_sound(&mut w, "water").await;
    w.wait().await;
    let screen = w.host.ctx.screen;
    let in_bar = |n: &&Node| n.rect.top() >= screen.bottom() - 81. && n.rect.bottom() <= screen.bottom() + 1.;
    assert!(w.host.ctx.access_nodes().iter().all(|n| n.label != label || !in_bar(&n)), "a local file has no tempo");
    assert!(w.host.ctx.access_nodes().iter().any(|n| n.label == song.title && in_bar(&n)), "the local song is still on the bar");
    w.save("sp-bar-local");
}

/// The best match for "Jazz" is the genre: it plays where it is, and opens its own page.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_genre_plays_and_opens() {
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        let found = Route::Search("jazz".into());
        w.go(found.clone()).await;
        let card = w.node("Jazz").expect("the genre").rect;
        let button = |w: &Walk, label: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == label && card.contains(n.rect.center())).map(|n| n.rect.center());
        w.at(card.center());
        w.wait().await;
        w.save(&format!("44-{tag}-genre-found"));
        let play = button(&w, "Play").expect("a play button");
        w.press(play);
        w.wait().await;
        assert_eq!(w.desk().route, found, "{tag}: it stays where it is");
        assert_eq!(w.desk().v.query, "jazz");
        let list = w.desk().audio.context_uri.clone();
        assert!(w.desk().audio.is_playing() && list.starts_with("spotify:playlist:"), "{tag}: {list}");
        w.press(button(&w, "Pause").expect("it plays"));
        w.wait().await;
        assert!(!w.desk().audio.is_playing(), "{tag}: the same button pauses");
        w.press(button(&w, "Play").expect("it is paused"));
        w.wait().await;
        assert!(w.desk().audio.is_playing() && w.desk().audio.context_uri == list, "{tag}: and goes on");
        w.press(card.min + vec2(40., 40.));
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:hills");
        assert!(w.desk().v.query.is_empty(), "{tag}: opening it is no search");
        w.save(&format!("45-{tag}-genre"));
        w.scroll_to("City pop", 300.).await;
        w.save(&format!("46-{tag}-genre-below"));
        w.click("City pop");
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:rain");
        w.save(&format!("47-{tag}-one-shelf"));
        w.go(Route::Search(String::new())).await;
        w.click("Indie");
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:water", "{tag}: Browse opens it too");
        w.go(found).await;
        w.right_press(w.find("Jazz").expect("the genre"));
        w.wait().await;
        w.click("Open");
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:hills", "{tag}: so does its menu");
    }
}
/// A cover rises a little under the pointer, and its page opens from there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_rise() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::home()).await;
    let (page, player) = (w.page(), w.desk().v.floating[0].top());
    let card = |n: &&Node| (n.rect.height() - n.rect.width() - 46.).abs() < 1. && n.rect.left() >= page.left() && n.rect.right() <= page.right() && n.rect.bottom() < player;
    let b = w.host.ctx.access_nodes().iter().find(card).expect("a card on the page").rect;
    let play = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Play" && b.contains(n.rect.center())).expect("its button").rect.top();
    w.at(Vec2::ZERO);
    w.wait().await;
    let rest = play(&w);
    w.save("94-cover-rests");
    w.at(b.min + vec2(30., 30.));
    w.strip("94-cover-rises", b.expand(12.), 16, 2);
    w.wait().await;
    w.save("94-cover-risen");
    assert!((rest - play(&w) - 4.).abs() < 0.1, "{rest} {}", play(&w));
    w.press(b.min + vec2(30., 30.));
    let from = w.desk().v.cover_morph.as_ref().expect("it opens from the card").from;
    assert!((b.top() - from.top() - 4.).abs() < 0.1, "{b:?} {from:?}");
    // Who wants less movement has none.
    w.go(Route::home()).await;
    w.desk().extra.reduce = true;
    w.at(b.min + vec2(32., 30.));
    w.frames(30);
    assert!((rest - play(&w)).abs() < 0.1);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn search_answers_twice() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    w.desk().extra.local_recent = vec![recent_item_from_track(&fixture::all_tracks()[0])];
    w.click("Search");
    w.wait().await;
    assert!(w.desk().v.search_history_open);
    w.save("40-recent-searches");
    // Typing searches Spotify a moment later, and leaves the library as it is.
    let shelf = w.shelf();
    w.text("ve");
    w.frames(4);
    assert!(!w.desk().v.search_history_open, "a query replaces the recent searches");
    assert_eq!(w.uri(), "spotify:playlist:m_rain");
    w.text("ra");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Search("vera".into()));
    assert_eq!(w.shelf(), shelf);
    w.save("41-typed");
    // What is opened from the library ends the search.
    let p = w.host.ctx.access_nodes().iter().find(|n| n.label == shelf[1] && n.rect.left() < 320.).expect("an entry of the library").rect.center();
    w.press(p);
    w.wait().await;
    assert!(w.desk().v.query.is_empty() && !matches!(w.desk().route, Route::Search(_)));
    w.go(Route::item("spotify:artist:vera")).await;
    // Ctrl+K keeps the page until something is typed, and Esc on the results returns to it.
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:vera");
    w.text("ода");
    w.wait().await;
    w.click("Tracks");
    w.wait().await;
    w.save("42-only-songs");
    assert!(w.find("Artists").is_some_and(|p| p.x > 320.), "found kinds stay in reach");
    w.click("All");
    w.key(Key::Char('k'), true, false);
    w.tap(Key::Escape);
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:vera");
    // A pasted link opens at once.
    w.click("Search");
    w.text("https://open.spotify.com/album/oda?si=x");
    w.wait().await;
    assert_eq!(w.uri(), "spotify:album:oda");
    assert!(w.desk().v.query.is_empty() && !w.desk().v.searching);
    // The field is there in the smallest window too.
    let mut w = Walk::playing(SMALL).await;
    w.key(Key::Char('k'), true, false);
    w.text("ода");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Search("ода".into()), "the field keeps the focus while results change");
    w.save("43-small-search");
    // Esc returns to the page, and then closes other things again.
    w.tap(Key::Escape);
    w.wait().await;
    assert!(!matches!(w.desk().route, Route::Search(_)) && !w.desk().v.searching);
    w.tap(Key::Char('q'));
    w.wait().await;
    w.tap(Key::Escape);
    assert!(w.desk().v.pane == Pane::None, "Esc closes the queue after a search");
    // The shortcut leaves the big player, which hides the field.
    w.go(Route::Search("vera".into())).await;
    w.desk().expand_player();
    w.wait().await;
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert!(!w.desk().v.expanded && w.desk().v.searching);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_keyboard_stays_in_an_open_menu() {
    let mut w = Walk::playing(SMALL).await;
    w.go(list("m_rain")).await;
    let from = w.node("Next").expect("a player").id;
    w.host.ctx.focus_with_keys(from);
    w.frames(1);
    // More artists than fit, all of one name.
    let mut song = fixture::all_tracks()[0].clone();
    let artist = |n: usize| ArtistRef { uri: format!("spotify:artist:{n}"), name: "Same Name".into(), ..Default::default() };
    song.artists = (0..30).map(artist).collect();
    song.artists.push(ArtistRef { uri: "spotify:artist:vera".into(), name: "Same Name".into(), ..Default::default() });
    w.app.0.popup(&mut w.host.ctx, menus::Menu::track(song.clone(), None));
    w.wait().await;
    let mut seen = HashSet::new();
    for _ in 0..40 {
        w.tap(Key::Tab);
        let name = w.on();
        assert!(!["", "Next", "Previous", "Search"].contains(&name.as_str()), "Tab left the menu for {name:?}");
        seen.insert(name);
    }
    assert!(seen.contains("Go to artist") && seen.contains("Sleep timer"), "{seen:?}");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().v.menu.is_none() && w.host.ctx.key_focus() == Some(from), "back to {:?}", w.on());

    w.app.0.popup(&mut w.host.ctx, menus::Menu::track(song, None));
    w.wait().await;
    // The pointer often lies on the menu. It has a say only when it moves.
    let resting = w.find("Play next").expect("a menu");
    w.at(resting);
    for _ in 0..40 {
        if w.on() != "Go to artist" {
            w.tap(Key::Down);
        }
    }
    w.tap(Key::Enter);
    w.wait().await;
    w.save("57-artists");
    for n in 0..31 {
        w.tap(Key::Down);
        w.frames(20);
        assert_eq!(w.on(), "Same Name", "line {n}");
        let id = w.host.ctx.key_focus();
        let line = w.host.ctx.access_nodes().iter().find(|n| Some(n.id) == id).unwrap().rect;
        assert!(line.top() > 0. && line.bottom() < w.size.1 as f32, "line {n} is at {line:?}");
    }
    w.save("57-last-artist");
    w.tap(Key::Enter);
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:vera", "the line that was chosen, not the first of that name");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn recent_searches_without_a_mouse() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    let songs: Vec<_> = fixture::all_tracks()[..12].iter().map(recent_item_from_track).collect();
    w.desk().extra.local_recent = songs;
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert!(w.desk().v.search_history_open);
    let names: Vec<String> = w.desk().history_items().iter().map(|i| i.title.clone()).collect();
    for name in &names {
        w.tap(Key::Down);
        w.frames(20);
        assert_eq!(&w.on(), name);
    }
    w.save("44-recent-with-keys");
    for _ in &names {
        w.tap(Key::Up);
        w.frames(20);
    }
    assert!(w.desk().v.search_history_open && w.desk().v.searching, "back in the field");
    // Tab goes the same way, and past the button that removes one.
    w.tap(Key::Tab);
    assert_eq!(w.on(), names[0]);
    w.tap(Key::Tab);
    assert_eq!(w.on(), "Remove from recent searches");
    w.tap(Key::Enter);
    w.wait().await;
    assert!(w.desk().v.search_history_open && w.desk().v.searching);
    assert!(!w.desk().history_items().iter().any(|i| i.title == names[0]));
    w.tap(Key::Down);
    w.tap(Key::Escape);
    w.wait().await;
    assert!(!w.desk().v.search_history_open);
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    w.tap(Key::Down);
    w.tap(Key::Enter);
    w.wait().await;
    assert!(!w.desk().v.search_history_open && w.uri() != "spotify:playlist:m_rain", "Enter opens it: {}", w.uri());
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn pointer_and_menus() {
    let mut w = Walk::playing(NORMAL).await;
    w.at(vec2(500., 164.));
    w.wait().await;
    w.save("50-hover-entry");
    w.at(vec2(600., 340.));
    w.wait().await;
    w.save("51-hover-tile");
    w.go(list("m_rain")).await;
    w.at(vec2(600., 382.));
    w.wait().await;
    w.save("52-hover-row");
    // A row under the player does not react to a pointer that is over the player.
    let bar = w.desk().v.floating[0];
    w.at(vec2(bar.left() + 300., bar.top() + 6.));
    w.wait().await;
    w.save("53-pointer-over-player");
    // The menu closes on Esc and keeps the panel open behind it.
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    w.click("More controls");
    w.wait().await;
    w.save("54-player-menu");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().v.pane == Pane::Details && w.find("Audio output").is_none());
    w.click("More controls");
    w.wait().await;
    w.click("Devices");
    w.wait().await;
    assert!(w.desk().v.pane == Pane::Connect);
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().v.pane == Pane::None);
    // Three thousand rows.
    w.go(Route::item(BAD_HUGE)).await;
    w.at(vec2(800., 500.));
    w.events(&[E::Scroll(vec2(0., -90_000.))]);
    w.wait().await;
    w.save("55-three-thousand");
    // With a menu open, a press on the player reaches the player and not the row behind it.
    let bar = w.desk().v.floating[0];
    w.right_press(vec2(800., 300.));
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))));
    w.wait().await;
    w.right_press(vec2(bar.left() + 330., bar.center().y));
    w.wait().await;
    assert!(w.desk().v.menu.is_none(), "the menu of a hidden row opened");
    // A playlist in a folder has the menu it has in the column, not the short one of a card.
    w.go(Route::Library("spotify:user:mira:folder:trips".into())).await;
    let tile = w.host.ctx.access_nodes().iter().find(|n| n.rect.left() > 320. && n.rect.height() > 150.).expect("a playlist in the folder").rect.center();
    w.right_press(tile);
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Library(_))));
    // It grows from under the pointer, and flows back there without being in the way.
    for n in 0..4 {
        w.frames(3);
        w.save(&format!("58-folder-menu-{n}"));
    }
    w.wait().await;
    w.save("58-folder-menu");
    w.tap(Key::Escape);
    for n in 4..7 {
        w.frames(3);
        w.save(&format!("58-folder-menu-{n}"));
    }
    w.wait().await;
    assert!(w.desk().v.menu.is_none());
    // The three dots in a row and in the head of a page: the menu covers the button it came from.
    w.go(list("m_rain")).await;
    let dots: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "More options" || n.label == "Song options").map(|n| n.rect).collect();
    let head = *dots.first().expect("three dots in the head");
    w.press(head.center());
    for n in 0..4 {
        w.frames(3);
        w.save(&format!("58-head-menu-{n}"));
    }
    w.wait().await;
    w.save("58-head-menu");
    assert_eq!(w.desk().v.menu_anchor, Some(head));
    // Its submenu comes out of the line, and a choice lets both flow back.
    w.tap(Key::Escape);
    w.wait().await;
    // The big player: a press on the cover plays or pauses, and the song has its menu there.
    w.click("Expand player");
    w.wait().await;
    let art = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Play" || n.label == "Pause").max_by(|a, b| a.rect.height().total_cmp(&b.rect.height())).expect("the cover").rect.center();
    let playing = w.desk().audio.is_playing();
    w.press(art);
    w.wait().await;
    assert_ne!(w.desk().audio.is_playing(), playing);
    w.press(art);
    w.wait().await;
    w.right_press(art);
    w.wait().await;
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))));
    w.save("59-song-menu");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("More controls");
    w.wait().await;
    w.click("Song options");
    w.wait().await;
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))), "the same menu without a mouse");
    w.tap(Key::Escape);
    w.wait().await;
    w.tap(Key::Escape);
    w.wait().await;
    w.go(Route::item(BAD_HUGE)).await;
    // The library folds to covers and back, and remembers it.
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().extra.compact && w.desk().v.rail);
    w.save("56-rail");
    w.go(Route::library()).await;
    w.save("56-rail-library");
    w.click("Library width");
    w.wait().await;
    assert!(!w.desk().extra.compact && !w.desk().v.rail);
    // The DJ button is in the player, so its panel opens upwards and stays on screen.
    for i in 0..4 {
        let p = w.desk().dj.anchor.center();
        w.press(p);
        w.frames(3);
        assert_eq!(w.desk().dj.open, i % 2 == 0, "rapid DJ press {i}");
    }
    w.desk().open_dj();
    for n in 0..4 {
        w.frames(5);
        w.save(&format!("57-dj-opens-{n}"));
    }
    w.wait().await;
    let (b, bar) = (w.desk().dj.bounds, w.desk().v.floating[0]);
    assert!(b.top() >= 0. && b.bottom() <= bar.top() && b.left() >= 0. && b.right() <= 1340., "{b:?}");
    w.save("57-dj");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_inspector_resizes() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    assert!(w.find("Panel width").is_none(), "nothing to drag while it is closed");
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    let usual = w.desk().look.side;
    let drag = |w: &mut Walk, dx: f32| {
        let p = w.find("Panel width").expect("an edge to drag");
        w.at(p);
        w.events(&[E::PointerDown]);
        for n in 1..=12 {
            w.at(p + vec2(dx * n as f32 / 12., 0.))
        }
        w.events(&[E::PointerUp]);
    };
    w.at(w.find("Panel width").unwrap());
    w.wait().await;
    w.save("64-inspector-edge");
    assert!(w.host.ctx.cursor == rust_glass::context::Cursor::ResizeHorizontal);
    let page = w.page();
    drag(&mut w, -60.);
    w.wait().await;
    assert!((w.desk().extra.side_width - (usual + 60.)).abs() < 1.5, "it follows the pointer: {}", w.desk().extra.side_width);
    assert!((page.right() - w.page().right() - 60.).abs() < 1.5, "and the page makes room");
    for (dx, width, name) in [(-900., 420., "wide"), (900., 280., "narrow")] {
        drag(&mut w, dx);
        w.wait().await;
        assert_eq!(w.desk().extra.side_width, width, "{name}");
        for (pane, tag) in [(Pane::Queue, "queue"), (Pane::Lyrics, "lyrics"), (Pane::Details, "details"), (Pane::Connect, "devices")] {
            w.desk().v.pane = pane;
            w.wait().await;
            w.save(&format!("65-inspector-{name}-{tag}"));
        }
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
    }
    let edge = w.node("Panel width").expect("an edge").id;
    w.host.ctx.set_focus(Some(edge));
    for (key, width) in [(Key::Left, 300.), (Key::Right, 280.), (Key::Right, 280.)] {
        w.tap(key);
        w.frames(2);
        assert_eq!(w.desk().extra.side_width, width, "{key:?}");
    }
    // The library next to it can still be as wide as the page allows.
    w.host.ctx.set_focus(None);
    drag(&mut w, -900.);
    w.wait().await;
    w.pull(1200.).await;
    assert!((w.page().width() - 420.).abs() < 1.5, "the page keeps its share: {:?}", w.page());
    w.save("66-inspector-and-library");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_card_is_dragged_to_the_library() {
    {
        let tag = "sp";
        for fold in [false, true] {
            let mut w = Walk::playing(NORMAL).await;
            w.desk().extra.compact = fold;
            w.go(Route::home()).await;
            let card = w.find("Daily Mix 2").expect("a card");
            let has = |w: &mut Walk| w.desk().library().iter().any(|i| i.name == "Daily Mix 2");
            assert!(!has(&mut w));
            let go = |w: &mut Walk, from: Vec2, to: Vec2| {
                for n in 1..=16 {
                    w.at(from + (to - from) * (n as f32 / 16.));
                }
                w.frames(30);
            };
            // Let go of on the page, it does nothing, and it does not open either.
            w.at(card);
            w.events(&[E::PointerDown]);
            go(&mut w, card, card + vec2(90., 40.));
            w.save(&format!("67-card-{tag}-{fold}-drag"));
            w.events(&[E::PointerUp]);
            w.wait().await;
            assert!(!has(&mut w) && w.desk().route == Route::home(), "{tag}: {:?}", w.desk().route);
            // The row stays where it was: a drag moves the card and not what it lies in.
            assert_eq!(w.find("Daily Mix 2"), Some(card), "{tag}");
            let shelf = vec2(40., 420.);
            w.at(card);
            w.events(&[E::PointerDown]);
            go(&mut w, card, shelf);
            w.save(&format!("67-card-{tag}-{fold}-over"));
            w.events(&[E::PointerUp]);
            w.frames(6);
            w.save(&format!("67-card-{tag}-{fold}-dropped"));
            // The made-up Spotify refuses it a moment later, and it goes again.
            assert!(has(&mut w) && w.desk().route == Route::home(), "{tag}: it is in the library");
            w.wait().await;
            w.click("Daily Mix 3");
            w.wait().await;
            assert!(w.desk().route != Route::home(), "{tag}: a click still opens a card");
        }
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_page_under_the_lyrics_does_not_come_back() {
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        for back in [false, true] {
            w.go(Route::home()).await;
            w.go(list("m_rain")).await;
            w.desk().v.pane = Pane::Lyrics;
            w.wait().await;
            w.save(&format!("71-covered-{tag}-{back}-0"));
            if back {
                w.desk().history_back()
            } else {
                w.desk().navigate_side(Route::home(), 0)
            }
            assert!(w.desk().v.prev_route.is_none() && w.desk().v.prev_page.is_none(), "{tag} {back}");
            for n in 1..=6 {
                w.frames(2);
                w.save(&format!("71-covered-{tag}-{back}-{n}"));
            }
            w.wait().await;
            assert!(w.desk().route == Route::home() && !w.desk().v.expanded && w.desk().v.pane != Pane::Lyrics);
        }
        // One that is in sight still goes as it did.
        w.go(list("m_rain")).await;
        w.desk().navigate_side(Route::home(), 0);
        assert!(w.desk().v.prev_route == Some(list("m_rain")), "{tag}");
        w.wait().await;
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_library_resizes() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    let usual = w.desk().look.side;
    w.at(w.find("Library width").expect("an edge to drag"));
    w.wait().await;
    w.save("64-library-edge");
    assert!(w.host.ctx.cursor == rust_glass::context::Cursor::ResizeHorizontal);
    w.pull(140.).await;
    assert_eq!(w.desk().extra.library_width, usual + 140., "it follows the pointer");
    w.save("65-library-wider");
    w.pull(1200.).await;
    assert_eq!(w.page().width(), 420., "and leaves the page its share");
    w.pull(-1200.).await;
    assert!(w.desk().extra.compact && w.desk().v.rail, "far to the left it folds to covers");
    w.pull(60.).await;
    assert!(w.desk().extra.compact, "a nudge is not enough to open it");
    w.pull(160.).await;
    assert!(!w.desk().extra.compact && w.desk().extra.library_width == 280.);
    // Folded there is nothing but places and covers. A press on the edge opens it as wide as it was.
    w.desk().extra.library_width = 360.;
    w.wait().await;
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().v.rail && ["Search in Library", "Playlists", "Podcasts"].iter().all(|n| w.find(n).is_none()));
    w.at(w.find("Library width").expect("an edge to press"));
    w.wait().await;
    w.save("66-library-folded");
    w.click("Library width");
    w.wait().await;
    assert!(!w.desk().v.rail && w.desk().extra.library_width == 360.);
    // The same without a mouse.
    w.desk().extra.library_width = 280.;
    w.wait().await;
    let edge = w.node("Library width").expect("an edge").id;
    w.host.ctx.set_focus(Some(edge));
    for (key, compact, width) in [(Key::Right, false, 300.), (Key::Left, false, 280.), (Key::Left, true, 280.), (Key::Right, false, 280.)] {
        w.tap(key);
        w.frames(2);
        assert_eq!((w.desk().extra.compact, w.desk().extra.library_width), (compact, width), "{key:?}");
    }
    // With a side panel the page still keeps its share.
    let mut w = Walk::playing((1100, 700)).await;
    w.desk().v.pane = Pane::Queue;
    w.desk().extra.library_width = 420.;
    w.wait().await;
    w.pull(200.).await;
    assert!(w.page().width() >= 420., "{:?}", w.page());
    w.save("66-library-and-queue");
    // A small window folds it by itself. It opens there too, but that is not what a wide one remembers.
    let mut w = Walk::playing(SMALL).await;
    w.desk().extra.library_width = 450.;
    assert!(w.desk().v.rail);
    w.click("Library width");
    w.wait().await;
    assert!(!w.desk().v.rail && w.find("Profile and settings").is_some() && w.page().width() >= 420.);
    assert_eq!(w.desk().extra.library_width, 450.);
    w.save("67-small-library");
    w.tap(Key::Char('q'));
    w.wait().await;
    assert!(w.desk().v.rail && w.find("Library width").is_none(), "the queue takes the room, so there is nothing to drag");
    w.tap(Key::Char('q'));
    w.wait().await;
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().v.rail && !w.desk().extra.compact);
    // A tile that never has room for it keeps the way to Settings and back above the page.
    let mut w = Walk::playing((632, 900)).await;
    assert!(w.find("Library width").is_none());
    w.click("Profile and settings");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Settings);
    w.save("67-narrow-tile");
    w.click("Back");
    w.wait().await;
    assert_eq!(w.desk().route, Route::home());
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_library_sorts_and_searches() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    let pins = ["Liked Songs", "Your Episodes", "Дорога домой"];
    let lower = |names: &[String]| names.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>();
    let recent = w.shelf();
    assert_eq!(&recent[..5], [pins[0], pins[1], pins[2], "Long Way Down to Water", "Rain on the window"], "what plays comes first, then what played last");
    w.click("Sort and view");
    w.wait().await;
    w.save("68-library-menu");
    w.click("Alphabetical");
    w.wait().await;
    let names = w.shelf();
    assert_eq!(names[..3], pins, "pins stay on top");
    assert!(lower(&names[3..]).is_sorted(), "{names:?}");
    w.click("Creator");
    w.wait().await;
    assert_eq!(&w.shelf()[3..5], ["Kitchen radio", "Новый плейлист"], "your own come first");
    w.click("Recently added");
    w.wait().await;
    assert_ne!(w.shelf(), recent);
    // The menu stays open, so views can be compared.
    for (n, view) in ["Compact list", "Compact grid", "Default grid", "Default list"].into_iter().enumerate() {
        w.click(view);
        w.wait().await;
        assert_eq!(w.shelf()[..3], pins, "{view}");
        w.save(&format!("68-library-view-{n}"));
    }
    w.click("Recents");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.find("Alphabetical").is_none() && w.shelf() == recent);
    // Covers alone are walked with four arrows, and wrap to more in a line when there is room.
    w.desk().extra.library_view = LibraryView::CompactGrid;
    w.desk().extra.library_width = 520.;
    w.wait().await;
    w.save("69-wide-compact-grid");
    let top = w.host.ctx.access_nodes().iter().find(|n| n.label == pins[0] && n.rect.left() < 320.).expect("the first cover").id;
    w.host.ctx.set_focus(Some(top));
    for (key, at) in [(Key::Right, 1), (Key::Down, 7), (Key::Left, 6), (Key::Up, 0)] {
        w.tap(key);
        w.frames(2);
        assert_eq!(w.desk().v.shelf_row, at, "{key:?}");
    }
    w.desk().extra.library_view = LibraryView::Grid;
    w.wait().await;
    w.save("69-wide-grid");
    // The search of the library leaves the page alone, and stays while its matches are opened.
    w.desk().extra.library_view = LibraryView::List;
    w.desk().extra.library_width = 0.;
    w.wait().await;
    w.click("Search in Library");
    w.wait().await;
    w.text("vera");
    w.wait().await;
    assert_eq!(w.uri(), "spotify:playlist:m_rain", "it does not search Spotify");
    assert_eq!(w.shelf(), ["Long Way Down to Water", "Vera Lund"], "names and creators match");
    w.save("69-library-search");
    let p = w.host.ctx.access_nodes().iter().find(|n| n.label == "Vera Lund" && n.rect.right() < 320.).expect("a match").rect.center();
    w.press(p);
    w.wait().await;
    assert_eq!((w.uri().as_str(), w.shelf().len()), ("spotify:artist:vera", 2));
    // Folded there is no field, so nothing may stay filtered by it.
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().found(false).is_some_and(|f| f.len() > 10));
    w.click("Library width");
    w.wait().await;
    // Closed and opened again it starts empty.
    w.click("Cancel search");
    w.wait().await;
    w.click("Search in Library");
    w.wait().await;
    // Playing an entry moves it to the front of Recents.
    w.tap(Key::Escape);
    w.wait().await;
    assert!(!w.desk().v.library_search && w.shelf() == recent, "Esc shows everything again");
    w.play("mikro", 0, 1_000, false).await;
    assert_eq!(w.shelf()[3], "Études for Small Rooms");
    // Spotify learns that later, so a load in between must not undo it. A like brings one, for example.
    w.desk().reload(Route::library());
    w.wait().await;
    assert_eq!(w.shelf()[3], "Études for Small Rooms");
    // On its page nothing moves away from under the pointer. The next visit has it in front.
    let tiles = |w: &Walk| {
        let mut at: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.rect.left() > 330. && n.rect.height() > 150.).map(|n| (n.rect.top() as i32, n.rect.left() as i32, n.label.clone())).collect();
        at.sort();
        at.into_iter().map(|n| n.2).collect::<Vec<_>>()
    };
    w.go(Route::library()).await;
    let before = tiles(&w);
    assert_eq!(before[3], "Études for Small Rooms");
    w.save("69-library-page");
    w.play("water", 0, 1_000, false).await;
    assert_eq!((w.shelf()[3].as_str(), tiles(&w)), ("Long Way Down to Water", before), "the column moves, the page does not");
    w.go(list("m_rain")).await;
    w.go(Route::library()).await;
    assert_eq!(tiles(&w)[3], "Long Way Down to Water");
    // What was just saved is the latest of all, before Spotify has answered.
    let new = LibraryItem { uri: "spotify:album:lime".into(), name: "LOOP 04".into(), kind: LibraryKind::Album, ..Default::default() };
    w.app.0.change(&mut w.host.ctx, crate::changes::Change::Save(new, true));
    w.events(&[]);
    assert_eq!(w.shelf()[3], "LOOP 04");
    w.wait().await;
    // Lists in folders are found, and only once.
    w.click("Search in Library");
    w.text("rain");
    w.wait().await;
    assert_eq!(w.shelf().iter().filter(|n| *n == "Rain on the window").count(), 1);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn zoom_by_keys() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    for (key, scale) in [('+', 1.1), ('=', 1.2), ('+', 1.3), ('+', 1.3)] {
        w.key(Key::Char(key), true, key == '+');
        w.frames(2);
        assert_eq!(w.host.ctx.pixels_per_point, scale);
    }
    w.wait().await;
    w.save("76-zoom-in");
    // It works while something is typed, and types nothing.
    w.key(Key::Char('0'), true, false);
    w.wait().await;
    assert_eq!(w.host.ctx.pixels_per_point, 1.);
    w.click("Search");
    for _ in 0..4 {
        w.key(Key::Char('-'), true, false);
    }
    w.frames(2);
    assert_eq!((w.host.ctx.pixels_per_point, w.desk().v.query.as_str()), (0.7, ""), "and stops at the smallest size");
    w.tap(Key::Escape);
    w.wait().await;
    w.save("77-zoom-out");
    // What an older version saved is as small as it gets, and one press leads away from it.
    w.desk().extra.zoom = -5;
    w.frames(2);
    assert_eq!(w.host.ctx.pixels_per_point, 0.7);
    w.key(Key::Char('+'), true, true);
    w.frames(2);
    assert_eq!(w.host.ctx.pixels_per_point, 0.8);
    // Another step would leave less than the smallest window.
    let mut w = Walk::playing((900, 640)).await;
    for scale in [1.1, 1.1] {
        w.key(Key::Char('+'), true, true);
        w.frames(2);
        assert_eq!(w.host.ctx.pixels_per_point, scale);
    }
    assert!(w.host.ctx.screen.width() >= MIN_SIZE.0 && w.host.ctx.screen.height() >= MIN_SIZE.1);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn keyboard_alone() {
    let mut w = Walk::playing(NORMAL).await;
    // Past the buttons, the places and the kinds to the list, which is one stop.
    let names: HashSet<String> = w.desk().library().iter().map(|i| i.name.clone()).filter(|n| n != "Liked Songs").collect();
    let mut stops = 0;
    while !names.contains(&w.on()) {
        w.tap(Key::Tab);
        w.frames(1);
        stops += 1;
        assert!(stops < 40, "Tab never gets to the list");
    }
    for _ in 0..16 {
        w.tap(Key::Down);
        w.frames(2);
    }
    w.wait().await;
    w.save("60-list-by-key");
    w.tap(Key::Enter);
    w.wait().await;
    assert!(w.uri().starts_with("spotify:"), "Enter opens the entry");
    for _ in 0..6 {
        w.tap(Key::Tab);
    }
    w.wait().await;
    w.save("61-tab-in-page");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_in_the_history_pauses() {
    let mut w = Walk::new(NORMAL).await;
    w.play("water", 1, 74_000, false).await;
    w.go(Route::Recents(0)).await;
    w.save("62-recents-playing");
    // The song is there three times. The pointer wakes only the one below it.
    let song = |w: &Walk, n: usize| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Long Way Down to Water" && n.rect.left() > 320. && n.rect.height() > 50.).nth(n).expect("the song and its album").rect;
    let last = song(&w, 0);
    w.at(vec2(last.right() - 28., last.center().y));
    w.wait().await;
    w.save("63-recents-hover");
    let list = w.desk().audio.context_uri.clone();
    w.press(vec2(last.right() - 28., last.center().y));
    w.wait().await;
    let audio = w.desk().audio.clone();
    assert!(audio.paused && audio.context_uri == list, "the button says Pause");
    w.press(vec2(last.right() - 28., last.center().y));
    w.wait().await;
    assert!(w.desk().audio.is_playing() && w.desk().audio.context_uri == list && w.desk().audio.position_ms > 70_000);
}
/// Fast and out-of-order input. Nothing here waits for motion or loading to finish.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn impatient() {
    let mut w = Walk::new(NORMAL).await;
    w.play("water", 0, 1_000, false).await;
    for n in 0..6 {
        w.click("Next");
        if n == 3 {
            w.frames(5);
            w.save("70-cover-turns");
        }
    }
    w.wait().await;
    assert_eq!(w.desk().audio.now_playing.as_ref().map(|t| t.uri.as_str()), Some("spotify:track:water6"), "six presses, six songs");
    // Panels, faster than they open.
    for key in ['q', 'l', 'q', 'q', 'l', 'l', 'q'] {
        w.tap(Key::Char(key));
    }
    assert!(w.desk().v.pane == Pane::Queue, "the last key wins");
    w.wait().await;
    w.tap(Key::Escape);
    assert!(w.desk().v.pane == Pane::None);
    // Pages, before the previous one has loaded.
    for r in ["spotify:album:oda", "spotify:artist:teo", "spotify:playlist:m_gym"] {
        w.desk().go(Route::item(r));
        w.frames(1);
    }
    w.desk().history_back();
    w.frames(1);
    w.desk().history_back();
    w.desk().history_forward();
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:teo");
    // The cover flies from the card to the head, there and back, also when interrupted.
    w.go(Route::home()).await;
    w.click("Daily Mix 3");
    w.frames(6);
    w.save("71-cover-flies");
    w.desk().history_back();
    w.frames(4);
    w.save("72-cover-returns");
    w.desk().history_forward();
    w.wait().await;
    w.save("73-cover-landed");
    assert!(w.desk().v.cover_morph.is_none(), "the flight ends");
    // An artist is square in the top grid and a circle on the page.
    w.go(Route::home()).await;
    let tile = w.host.ctx.access_nodes().iter().find(|n| n.label == "Juno Vale" && n.rect.left() > 320.).expect("an artist in the grid").rect.center();
    w.press(tile);
    w.frames(5);
    w.save("75-artist-flies");
    w.wait().await;
    // A query typed letter by letter, replaced and submitted before any answer.
    w.key(Key::Char('k'), true, false);
    for s in ["н", "о", "ч", "ь"] {
        w.text(s);
    }
    w.key(Key::Char('a'), true, false);
    w.text("glass");
    w.tap(Key::Enter);
    assert_eq!(w.desk().route, Route::Search("glass".into()), "at once, not after the pause in typing");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Search("glass".into()));
    // The big player in and out.
    for _ in 0..3 {
        w.tap(Key::F(11));
        w.frames(4);
    }
    for _ in 0..3 {
        w.tap(Key::Escape);
    }
    w.wait().await;
    assert!(!w.desk().v.expanded);
    w.save("74-after-all");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn tuner_changes_the_layout_while_it_runs() {
    let mut w = Walk::playing(NORMAL).await;
    assert!(w.find("Glass blur").is_none(), "closed until asked for");
    w.key(Key::Char('t'), true, true);
    w.wait().await;
    w.save("80-tuner");
    let row = w.find("Row height").expect("a named slider");
    w.at(row);
    w.events(&[E::PointerDown]);
    w.at(row + vec2(60., 0.));
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert!(w.desk().look.row > Look::default().row);
    w.click("Reset");
    w.frames(2);
    assert_eq!(w.desk().look, Look::default());
    // The far ends of the sliders still give a usable window.
    w.key(Key::Char('t'), true, true);
    w.desk().look = Look { side: 240., gap: 28., row: 64., card: 260., radius: 40., ..Default::default() };
    w.go(list("m_rain")).await;
    w.save("81-loose");
    w.desk().look = Look { side: 420., gap: 4., row: 38., card: 120., radius: 8., ..Default::default() };
    w.go(Route::home()).await;
    w.save("82-tight");
}
/// The profile header darkens from the first scroll and shows no gaps around the sticky bar.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn profile_looks_the_same_at_every_size() {
    for size in [(1800, 1000), NORMAL, (1100, 800), (900, 760)] {
        let mut w = Walk::playing(size).await;
        w.go(Route::User("spotify:user:loop".into())).await;
        let tag = format!("profile-{}", size.0);
        w.save(&tag);
        // The colored part ends below the picture and above the buttons.
        let (_, art) = w.desk().v.hero_current.clone().expect("a picture");
        let button = w.node("Follow").expect("a button to follow").rect;
        assert!(button.top() > art.bottom() + 22., "{size:?}: {art:?} {button:?}");
        assert_eq!(art.left(), button.left(), "{size:?}");
        w.at(button.center());
        w.frames(30);
        w.save(&format!("{tag}-hover"));
        w.press(button.center());
        w.frames(4);
        w.save(&format!("{tag}-press"));
        w.wait().await;
        // Longer words, and a profile that is followed.
        i18n::set(i18n::Language::Russian);
        let route = w.desk().route.clone();
        let Some(Page::User(mut p)) = w.desk().pages.get(&route).map(|p| (**p).clone()) else { panic!("no profile") };
        p.is_following = true;
        p.following = 1;
        w.desk().pages.insert(route, Arc::new(Page::User(p)));
        w.wait().await;
        w.save(&format!("{tag}-followed"));
        assert!(w.find("Уже подписаны").is_some());
        i18n::set(i18n::Language::English);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_library_header() {
    let mut w = Walk::playing(NORMAL).await;
    w.desk().extra.library_width = 360.;
    w.at(vec2(900., 500.));
    w.wait().await;
    w.save("lib-0-rest");
    let title = w.find("Collapse Your Library").expect("the name of the library");
    w.at(title + vec2(0., 300.));
    for n in 1..=4 {
        w.frames(5);
        w.save(&format!("lib-1-near-{n}"));
    }
    w.at(title);
    w.frames(40);
    w.save("lib-2-fold-hover");
    w.click("Create");
    w.frames(40);
    w.save("lib-3-create");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Sort and view");
    w.wait().await;
    w.save("lib-4-sort");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Expand Your Library");
    w.wait().await;
    assert_eq!(w.desk().route, Route::library());
    w.save("lib-5-whole");
    w.click("Collapse Your Library");
    w.wait().await;
    assert!(w.desk().v.rail);
    w.at(vec2(900., 500.));
    w.frames(40);
    w.save("lib-6-rail");
    let open = w.find("Open library").expect("the way back");
    w.at(open);
    w.frames(40);
    w.save("lib-7-rail-hover");
    w.press(open);
    w.wait().await;
    assert!(!w.desk().v.rail);
    i18n::set(i18n::Language::Russian);
    w.at(title);
    w.wait().await;
    w.save("lib-8-russian");
    w.desk().extra.library_width = 320.;
    w.wait().await;
    w.save("lib-8-russian-320");
    i18n::set(i18n::Language::English);
    // In the narrowest column the words give way to the icons.
    w.desk().extra.library_width = 280.;
    w.at(title);
    w.wait().await;
    w.save("lib-8-narrow");
    assert!(w.find("Create playlist or folder").is_some() || w.find("Create").is_some());
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn profile_header_covers_the_page() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::User("spotify:user:mira".into())).await;
    w.save("prof-0-top");
    w.at(vec2(900., 500.));
    for (n, y) in [18., 32., 31., 30., 30.].into_iter().enumerate() {
        w.events(&[E::Scroll(vec2(0., -y))]);
        w.wait().await;
        w.save(&format!("prof-{}-scroll", n + 1));
    }
    assert!(w.desk().v.page_scroll > 100., "scrolled: {}", w.desk().v.page_scroll);
}
/// Two lines timed to overlap are drawn and animated together as two voices.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn two_voices_are_sung_together() {
    let mut w = Walk::playing(NORMAL).await;
    let uri = w.desk().audio.now_playing.as_ref().unwrap().uri.clone();
    let line = |start_ms: u64, end_ms: u64, words: &str| lyrics::LyricLine {
        start_ms,
        end_ms: Some(end_ms),
        words: words.into(),
        ..Default::default()
    };
    let page = lyrics::Lyrics {
        sync_type: "LINE_SYNCED".into(),
        lines: vec![
            line(6_000, 10_000, "I will follow the river"),
            line(7_500, 11_500, "Follow the river home"),
            line(12_000, 15_000, "And the lights are calling"),
        ],
        provider_display_name: Some("Rustify fixtures".into()),
        ..Default::default()
    };
    w.desk().pages.insert(Route::Lyrics(uri.clone()), Arc::new(Page::Lyrics(page)));
    w.desk().extra.lyric_mode = LyricMode::Fill;
    w.desk().v.pane = Pane::Lyrics;
    for (n, ms) in [6_500, 8_000, 9_500, 11_000, 12_500].into_iter().enumerate() {
        w.desk().player.seek_ms(ms);
        w.wait().await;
        w.save(&format!("duet-{n}-{ms}"));
    }
}
/// What people see on Full HD, QHD and 4K without scaling, in a full screen window.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_monitor() {
    for (size, tag) in [((1920, 1080), "full-hd"), ((2560, 1440), "qhd"), ((3840, 2160), "4k")] {
        let mut w = Walk::scaled(size, USUAL * display_scale(size.1 as f32)).await;
        w.play("water", 1, 74_000, true).await;
        w.go(Route::home()).await;
        w.save(&format!("78-{tag}-home"));
        w.go(list("m_road")).await;
        w.save(&format!("78-{tag}-playlist"));
    }
}
/// Plays noise and a few tones under the cover of an album: the songs of the fixture are silent,
/// and nothing but sound moves the bars.
async fn play_sound(w: &mut Walk, album: &str) {
    let uri = "spotify:local:sound";
    let path = local_files::registry_path().with_file_name("sound.wav");
    let (rate, len) = (44_100u32, 44_100 * 300u32);
    let mut wav = Vec::with_capacity(len as usize * 2 + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend((len * 2 + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend([rate, rate * 2].map(u32::to_le_bytes).concat());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend((len * 2).to_le_bytes());
    let (mut seed, mut low) = (1u32, 0f32);
    for n in 0..len {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = seed as f32 / u32::MAX as f32 - 0.5;
        low = low * 0.985 + noise * 0.05;
        let t = n as f64 / rate as f64;
        let tones: f64 = [(55., 0.2), (110., 0.12), (330., 0.05), (880., 0.03), (2_640., 0.012)].map(|(hz, k)| k * (t * hz * std::f64::consts::TAU).sin()).iter().sum();
        wav.extend((((low + noise * 0.03 + tones as f32) * 24_000.) as i16).to_le_bytes());
    }
    std::fs::write(&path, wav).expect("a profile to write to");
    let r = Route::item(&format!("spotify:album:{album}"));
    w.desk().ensure(&r);
    w.wait().await;
    let page = w.desk().pages[&r].clone();
    let mut track = page.playback().expect("a playable page").2[1].clone();
    (track.uri, track.duration_ms) = (uri.into(), len as u64 * 1000 / rate as u64);
    let file = local_files::LocalFile { uri: uri.into(), path, title: track.title.clone(), artist: String::new(), album: String::new(), duration_ms: track.duration_ms, playable: true, disk: None };
    local_files::save_registry(&[file]).expect("a profile to write to");
    w.desk().start("Sound", uri, &[track], 0);
    w.wait().await;
    assert!(w.desk().audio.is_playing(), "{:?}", w.desk().audio.error);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn player_bar_columns() {
    struct Bar(Desk, ImageId, f32);
    impl App for Bar {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            background(ctx, self.1, 0x8056fa);
            let small = self.2 < playback::SMALL_BAR;
            let a = rect(8., 8., self.2, if small { 104. } else { 84. });
            Panel::new("bar", a).padding(0.).show(ctx, |ui| self.0.player_bar(ui, a, small));
        }
    }
    let Walk { mut host, app: Demo(desk, glow, _), out, .. } = Walk::new((1060, 540)).await;
    let mut bar = Bar(desk, glow, 0.);
    for (case, title, second) in [
        ("artists", "8 миля", "VILLIAN"),
        ("long", "8 миля — a very long title with a featured artist and a remix", "The very long second artist name"),
    ] {
        Arc::make_mut(&mut bar.0.audio).now_playing = Some(Track {
            uri: "spotify:track:fixture".into(), title: title.into(), explicit: true,
            artist_names: "E madk1d".into(),
            artists: ["E madk1d", second].into_iter().map(|name| ArtistRef {
                name: name.into(), uri: format!("spotify:artist:{name}"),
            }).collect(),
            ..Default::default()
        });
        for width in [340, 400, 639, 640, 736, 859, 860, 1040] {
            bar.2 = width as f32;
            host.step(&mut bar, 0.05, &[]);
            let find = |s: &str| host.ctx.access_nodes().iter().find(|n| n.label == s).map(|n| n.rect);
            let heart = find("Add to Liked Songs");
            if width == 340 {
                assert!(heart.is_none());
                continue;
            }
            let heart = heart.expect("heart");
            assert!(heart.right() < find(if width < 640 { "Previous" } else { "Shuffle" }).unwrap().left());
            for label in [title, "E madk1d", second] {
                if let Some(column) = find(label) {
                    assert!(column.right() + 7. <= heart.left(), "{width}: {label}");
                }
            }
            if width == 1040 && case == "artists" {
                assert!((heart.left() - find(second).unwrap().right() - 8.).abs() < 1.);
            }
            let image = image::RgbaImage::from_raw(1060, 540, host.pixels()).unwrap();
            image::imageops::crop_imm(&image, 0, 0, width + 16, 120).to_image()
                .save(out.join(format!("bar-{case}-{width}.png"))).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn equalizer() {
    let band = |w: &Walk, hz: u32| w.node(&format!("{hz} Hz equalizer")).expect("a band").rect;
    let mut w = Walk::new(NORMAL).await;
    play_sound(&mut w, "water").await;
    w.go(Route::Settings).await;
    w.scroll_to("Equalizer", 110.).await;
    let rest = vec2(330., 40.);
    w.at(rest);
    w.wait().await;
    w.save("90-equalizer-off");
    assert!(w.desk().v.eq.levels.iter().any(|v| *v > 0.3), "the bars move at volume 0");
    w.click("Equalizer");
    w.click("Flat");
    w.wait().await;
    w.click("Bass Booster");
    w.at(rest);
    w.wait().await;
    assert!(w.desk().extra.eq_enabled && w.desk().extra.eq_gains[0] > 0.);
    w.save("91-equalizer-basic");
    // One band by hand: drag, arrows, double click, undo.
    let a = band(&w, 1000);
    w.at(a.center());
    w.wait().await;
    w.save("92-equalizer-hover");
    w.events(&[E::PointerDown]);
    w.at(vec2(a.center().x, a.top() + 30.));
    w.wait().await;
    w.save("93-equalizer-drag");
    w.events(&[E::PointerUp]);
    let gain = w.desk().extra.eq_gains[3];
    assert!(gain > 3., "{gain}");
    // Taken by its point, off its middle, a band stays where it is until the hand moves.
    let mid = a.center().y;
    let at = vec2(a.center().x + 5., mid - gain * (a.height() - 24. - 12.) * 0.5 / 6. + 7.);
    w.at(at);
    w.events(&[E::PointerDown]);
    w.frames(3);
    assert_eq!(w.desk().extra.eq_gains[3], gain);
    w.at(at + vec2(0., 12.));
    w.events(&[E::PointerUp]);
    w.frames(3);
    let moved = w.desk().extra.eq_gains[3];
    assert!((gain - moved - 1.).abs() < 0.25, "12 points are about one decibel: {gain} {moved}");
    w.wait().await;
    let gain = moved;
    let id = w.node("1000 Hz equalizer").expect("a band").id;
    w.host.ctx.set_focus(Some(id));
    w.tap(Key::Down);
    assert!((w.desk().extra.eq_gains[3] - gain).abs() <= 0.51 && w.desk().extra.eq_gains[3] < gain);
    w.wait().await;
    w.press(a.center() + vec2(0., 30.));
    w.press(a.center() + vec2(0., 30.));
    w.frames(2);
    assert_eq!(w.desk().extra.eq_gains[3], 0., "a double click resets");
    w.click("Undo");
    w.frames(2);
    assert_ne!(w.desk().extra.eq_gains[3], 0.);
    // Pro, with the preamp by hand and a name.
    w.click("Pro");
    w.wait().await;
    for (hz, dy) in [(30, -50.), (95, 24.), (250, -14.), (630, 40.), (4800, -36.), (8000, 60.)] {
        let p = band(&w, hz).center() + vec2(0., dy);
        w.press(p);
        w.frames(2);
    }
    w.click("Auto preamp");
    w.at(rest);
    w.wait().await;
    w.save("94-equalizer-pro");
    w.click("Equalizer");
    w.wait().await;
    w.save("94-equalizer-pro-off");
    w.click("Equalizer");
    w.click("Save as preset");
    w.wait().await;
    w.click("Preset name");
    w.text("Kitchen");
    w.wait().await;
    w.save("95-equalizer-naming");
    w.tap(Key::Enter);
    w.wait().await;
    assert_eq!(w.desk().extra.eq_name.as_deref(), Some("Kitchen"));
    // The response, by pointer and by key.
    w.click("Response");
    w.wait().await;
    let line = w.node("Frequency response").expect("the response").clone();
    w.at(line.rect.center() + vec2(-40., 0.));
    w.wait().await;
    w.save("96-equalizer-response");
    w.click("Equalizer");
    w.wait().await;
    w.save("96-equalizer-response-off");
    w.click("Equalizer");
    w.at(rest);
    w.click("Edit bands");
    w.frames(2);
    w.click("Response");
    w.frames(2);
    w.tap(Key::Tab);
    let mut presses = 0;
    while !w.host.ctx.shows_focus(line.id) {
        w.tap(Key::Tab);
        w.frames(1);
        presses += 1;
        assert!(presses < 80, "Tab never gets to the response");
    }
    w.wait().await;
    let before = w.node("Frequency response").and_then(|n| n.value.clone());
    w.tap(Key::Left);
    w.frames(2);
    assert_ne!(w.node("Frequency response").and_then(|n| n.value.clone()), before);
    w.save("97-equalizer-response-by-key");
    // Paused, the bars rest.
    w.click("Edit bands");
    w.desk().player.send(PlayerCommand::SetPaused(true));
    w.at(rest);
    w.wait().await;
    w.save("98-equalizer-paused");
    // The hardest backdrop there is.
    play_sound(&mut w, "harbor").await;
    w.save("99-equalizer-light-cover");
}
/// The smallest window, and the narrowest card with everything it can hold.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn equalizer_in_small_windows() {
    let mut w = Walk::new(SMALL).await;
    play_sound(&mut w, "harbor").await;
    let extra = &mut w.desk().extra;
    (extra.eq_enabled, extra.eq_preamp, extra.eq_gains) = (true, Some(-3.5), [4.5, -2.5, 0., 1.5, -6., 6.]);
    (extra.eq_preset, extra.eq_effect) = (EQ_CUSTOM, 2);
    w.go(Route::Settings).await;
    w.scroll_to("Equalizer", 60.).await;
    w.save("9a-equalizer-small");
    for (width, tag) in [(856, "narrow"), (760, "narrowest")] {
        let mut w = Walk::new((width, 900)).await;
        play_sound(&mut w, "harbor").await;
        let extra = &mut w.desk().extra;
        (extra.eq_enabled, extra.eq_pro, extra.eq_preamp, extra.eq_gains) = (true, true, Some(-3.5), [4.5, -2.5, 0., 1.5, -5.5, 6.]);
        (extra.eq_detail, extra.eq_preset, extra.eq_effect) = ([-1.5, 3.5, -4.5, 2.5, -3.5, 5.5], EQ_CUSTOM, 2);
        w.desk().v.pane = Pane::Queue;
        w.go(Route::Settings).await;
        w.scroll_to("Equalizer", 60.).await;
        w.click("Save as preset");
        w.frames(2);
        w.click("Preset name");
        w.text("A name of 24 letters, ok");
        w.tap(Key::Enter);
        w.wait().await;
        w.save(&format!("9b-equalizer-{tag}"));
        w.click("Response");
        w.at(vec2(300., 300.));
        w.wait().await;
        w.save(&format!("9c-equalizer-{tag}-response"));
        w.click("Edit bands");
        // Another device plays: there are no samples to show, so there is a way to get them.
        w.desk().player.send(PlayerCommand::SetPaused(true));
        w.wait().await;
        w.desk().extra.no_connect = false;
        let device = crate::connect::DeviceView { id: "tv".into(), name: "Living room".into(), is_active: true, ..Default::default() };
        let cluster = crate::connect::ClusterView { active_device_id: "tv".into(), devices: vec![device], ..Default::default() };
        w.desk().v.connect = crate::connect::ConnectState { enabled: true, connected: true, cluster: Some(cluster), ..Default::default() };
        w.wait().await;
        w.save(&format!("9d-equalizer-{tag}-remote"));
        w.click("Play on Rustify to see the spectrum");
        assert!(w.desk().v.pane == Pane::Connect);
    }
}
/// The settings close the lyrics, which would lie over their switches, and the rows of the page stay below the
/// title bar, whatever has been scrolled.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn settings_and_the_title_bar() {
    {
        let tag = "flat";
        let mut w = Walk::playing((1496, 939)).await;
        w.go(list("m_road")).await;
        let title = |w: &Walk| w.host.ctx.pressable_at_pointer().is_none_or(|o| o <= Order::Content);
        if !chrome::OWN_FRAME {
            // Rows of the page are below the title bar now.
            w.at(vec2(760., 500.));
            for _ in 0..6 {
                w.events(&[E::Scroll(vec2(0., -80.))]);
            }
            w.wait().await;
            w.at(vec2(760., 24.));
            w.frames(2);
            assert!(w.desk().v.page_scroll > 100., "{tag}: the wheel does not reach the page from the title bar");
            assert!(title(&w), "{tag}: something of the page takes the title bar");
            let song = w.desk().audio.now_playing.clone().expect("a song").uri;
            w.press(vec2(760., 24.));
            w.press(vec2(760., 24.));
            w.wait().await;
            assert_eq!((w.desk().audio.now_playing.clone().expect("a song").uri, &w.desk().route), (song, &list("m_road")), "{tag}: a click went through the title bar");
        }
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        w.save(&format!("9e-settings-{tag}-lyrics"));
        w.click("Profile and settings");
        w.frames(2);
        // The settings are a page like the others.
        assert!(w.desk().route == Route::Settings);
    }
}
/// The pencil of a device opens a field in its line.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn devices_get_names() {
    use crate::connect::{ClusterView, ConnectState, DeviceKind, DeviceView};
    let label = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == s);
    {
        let tag = "spotify";
        let mut w = Walk::playing(NORMAL).await;
        w.desk().extra.device_names.clear();
        w.desk().extra.no_connect = false;
        let device = |id: &str, name: &str, kind| DeviceView { id: id.into(), name: name.into(), kind, can_play: true, can_transfer: true, can_be_controlled: true, ..Default::default() };
        let devices = vec![
            DeviceView { is_active: true, ..device("tv", "Living room", DeviceKind::Tv) },
            DeviceView { is_self: true, ..device("me", "Rustify", DeviceKind::Computer) },
            device("id", "9f3c51d2e8a94b7c9f3c51d2e8a94b7c9f3c51d2", DeviceKind::Speaker),
            DeviceView { is_offline: true, ..device("car", "Car", DeviceKind::Automobile) },
        ];
        let cluster = ClusterView { active_device_id: "tv".into(), devices, ..Default::default() };
        w.desk().v.connect = ConnectState { enabled: true, connected: true, local_id: "me".into(), cluster: Some(cluster), ..Default::default() };
        w.desk().v.pane = Pane::Connect;
        w.wait().await;
        w.save(&format!("25-names-{tag}"));
        // The keyboard gets to every pencil, and shows it.
        let line = w.node("9f3c51d2e8a94b7c9f3c51d2e8a94b7c9f3c51d2").unwrap().rect;
        let pencil = |w: &Walk, line: Rect| {
            let all = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Rename");
            all.map(|n| n.rect.center()).find(|p| p.y > line.top() && p.y < line.bottom()).expect("a pencil")
        };
        let id = w.node("9f3c51d2e8a94b7c9f3c51d2e8a94b7c9f3c51d2").unwrap().id;
        w.host.ctx.set_focus(Some(id));
        w.tap(Key::Tab);
        w.frames(40);
        assert_eq!(w.on(), "Rename", "right after the line");
        w.save(&format!("25-names-{tag}-keyboard"));
        w.host.ctx.set_focus(None);
        w.at(line.center());
        w.frames(40);
        w.save(&format!("25-names-{tag}-pencil"));
        let at = pencil(&w, line);
        w.press(at);
        for n in 1..=4 {
            w.frames(9);
            w.save(&format!("25-names-{tag}-opens-{n}"));
        }
        w.wait().await;
        assert!(w.desk().v.editing && label(&w, "Save") && label(&w, "Cancel"));
        // The old name is selected, so typing takes its place.
        w.host.step(&mut w.app, 0.016, &[E::Text("Kitchen".into())]);
        w.wait().await;
        w.save(&format!("25-names-{tag}-typed"));
        w.click("Save");
        w.wait().await;
        assert_eq!(w.desk().extra.device_names.get("id").map(String::as_str), Some("Kitchen"));
        assert!(label(&w, "Kitchen") && !label(&w, "Save"));
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("25-names-{tag}-saved"));
        // Escape keeps the name and the panel, and Enter saves. An empty name brings back the usual one.
        let line = w.node("Kitchen").unwrap().rect;
        w.at(line.center());
        w.frames(40);
        let at = pencil(&w, line);
        w.press(at);
        w.wait().await;
        w.host.step(&mut w.app, 0.016, &[E::Text("!".into())]);
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.pane == Pane::Connect && label(&w, "Kitchen") && !label(&w, "Save"));
        w.at(line.center());
        w.frames(40);
        let at = pencil(&w, line);
        w.press(at);
        w.wait().await;
        w.tap(Key::Backspace);
        w.wait().await;
        w.save(&format!("25-names-{tag}-empty"));
        w.tap(Key::Enter);
        w.wait().await;
        assert!(w.desk().extra.device_names.is_empty());
    }
}
/// The switch below the devices lets Rustify play something else than they do. The song here goes
/// on, and the settings have the same switch.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn devices_play_on_their_own() {
    use crate::connect::{ClusterView, ConnectState, DeviceKind, DeviceView};
    let label = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == s);
    let (sync, again) = ("Sync with Connect", "Try again");
    for (size, tag) in [(NORMAL, "spotify"), (SMALL, "small")] {
        let mut w = Walk::new(size).await;
        w.play("water", 1, 74_000, false).await;
        w.desk().extra.no_connect = false;
        let me = w.desk().v.connect.local_id.clone();
        let device = |id: &str, name: &str, kind| DeviceView { id: id.into(), name: name.into(), kind, can_play: true, can_transfer: true, ..Default::default() };
        let devices = vec![DeviceView { is_self: true, ..device(&me, crate::connect::device_name(), DeviceKind::Computer) }, device("phone", "Phone", DeviceKind::Phone), device("tv", "Living room", DeviceKind::Tv)];
        let cluster = ClusterView { active_device_id: me.clone(), devices, ..Default::default() };
        let state = ConnectState { enabled: true, connected: true, local_id: me, cluster: Some(cluster), ..Default::default() };
        w.desk().v.connect = state.clone();
        w.desk().v.pane = Pane::Connect;
        w.wait().await;
        assert!(label(&w, "Phone") && label(&w, "Don't see your device?"));
        w.save(&format!("27-sync-{tag}-on"));
        let place = w.find(sync).expect("a switch");
        w.press(place);
        for n in 1..=4 {
            w.frames(6);
            w.save(&format!("27-sync-{tag}-goes-{n}"));
        }
        w.at(Vec2::ZERO);
        w.wait().await;
        assert!(w.desk().extra.no_connect && !label(&w, "Phone") && !label(&w, "Don't see your device?"));
        assert!(w.desk().audio.is_playing(), "the song here goes on");
        assert_eq!(w.find(sync), Some(place), "the switch stays under the pointer");
        w.save(&format!("27-sync-{tag}-off"));
        // The keyboard turns it on, and the devices are not there at once.
        let id = w.node(sync).unwrap().id;
        w.host.ctx.set_focus(Some(id));
        w.tap(Key::Enter);
        w.wait().await;
        assert!(!w.desk().extra.no_connect && !label(&w, again));
        assert!(w.desk().audio.is_playing(), "and still does");
        w.save(&format!("27-sync-{tag}-connecting"));
        w.host.ctx.set_focus(None);
        w.desk().v.connect = ConnectState { cluster: None, connected: false, status: "Connection timed out".into(), ..state.clone() };
        w.wait().await;
        assert!(label(&w, again));
        w.save(&format!("27-sync-{tag}-failed"));
        // No translation is too long for its line.
        for language in i18n::Language::ALL.into_iter().filter(|_| tag == "small") {
            i18n::set(language);
            for off in [false, true] {
                w.desk().extra.no_connect = off;
                w.wait().await;
                w.save(&format!("27-sync-{tag}-{}-{off}", language.index()));
            }
        }
        i18n::set(i18n::Language::English);
        w.desk().extra.no_connect = false;
        w.desk().v.connect = state;
        w.wait().await;
        assert!(label(&w, "Phone") && !label(&w, again));
        w.desk().v.outputs = Some(["Speakers (Realtek)", "Headphones"].map(|n| (n.to_string(), n.to_string())).into());
        w.desk().v.pane = Pane::AudioOutput;
        w.wait().await;
        w.click("Headphones");
        w.wait().await;
        assert_eq!(w.desk().extra.output.as_deref(), Some("Headphones"));
        w.save(&format!("27-sync-{tag}-output"));
        w.click("System default");
        w.desk().v.pane = Pane::Connect;
        w.wait().await;
        // The settings say the same, whichever of the two is used.
        w.click(sync);
        w.go(Route::Settings).await;
        w.scroll_to("Spotify Connect (beta)", 200.).await;
        w.save(&format!("27-sync-{tag}-settings"));
        w.click("Spotify Connect (beta)");
        w.wait().await;
        assert!(!w.desk().extra.no_connect);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn zoom_in_settings() {
    let scale = |w: &Walk| w.host.ctx.pixels_per_point;
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to("100%", 420.).await;
    for (label, expected) in [("120%", 1.2), ("70%", 0.7), ("Spacious zoom", 1.3), ("Dense zoom", 0.7), ("Default zoom", 1.), ("90%", 0.9)] {
        w.scroll_to("100%", 300.).await;
        w.click(label);
        w.wait().await;
        assert_eq!(scale(&w), expected, "{label}");
    }
    w.click("Reset zoom level");
    w.wait().await;
    assert_eq!((scale(&w), w.desk().extra.zoom), (1., 0));
    // One Tab stop, and the arrows move on from there. The focus follows the choice.
    let stop = |w: &Walk, label: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == label).expect("a stop").id;
    let id = stop(&w, "100%");
    w.host.ctx.set_focus(Some(id));
    for (key, expected) in [(Key::Right, 1.1), (Key::Right, 1.2), (Key::Left, 1.1), (Key::Left, 1.), (Key::Left, 0.9)] {
        w.tap(key);
        w.frames(3);
        assert_eq!(scale(&w), expected, "{key:?}");
    }
    w.tap(Key::Tab);
    w.key(Key::Tab, false, true);
    w.wait().await;
    let id = stop(&w, "90%");
    assert!(w.host.ctx.shows_focus(id), "Tab returns to the chosen stop");
    w.save("78-zoom-focus");
    // A step the window has no room for changes nothing and says why.
    let mut w = Walk::playing(SMALL).await;
    w.go(Route::Settings).await;
    w.scroll_to("100%", 300.).await;
    w.click("130%");
    w.frames(20);
    assert_eq!((scale(&w), w.desk().extra.zoom), (1., 0));
    w.save("79-zoom-no-room");
    // The same when the window became too small after the choice.
    let mut w = Walk::playing(SMALL).await;
    w.app.2 = 1.;
    w.desk().extra.zoom = 3;
    w.go(Route::Settings).await;
    w.scroll_to("100%", 300.).await;
    w.click("120%");
    w.frames(20);
    assert_eq!((scale(&w), w.desk().extra.zoom), (1., 2));
    w.save("79-zoom-shrunk-window");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn settings_at_every_size() {
    const CLOSE: &str = "Close button should minimize the Rustify window";
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal"), (WIDE, "wide"), ((2560, 1400), "huge")] {
        let mut w = Walk::playing(size).await;
        w.go(Route::Settings).await;
        w.save(&format!("90-{tag}-settings"));
        for (pane, zoom, also) in [(Pane::None, 0, ""), (Pane::Queue, 0, "-queue"), (Pane::None, 3, "-130")] {
            // The smallest window has no room to zoom in.
            if size == SMALL && zoom > 0 {
                continue;
            }
            w.desk().v.pane = pane;
            w.desk().extra.zoom = zoom;
            w.wait().await;
            w.scroll_to("100%", 260.).await;
            let (a, page) = (w.node("100%").expect("the usual size").rect, w.page());
            assert!((a.center().x - page.center().x).abs() <= 1., "{tag}{also}: the settings are not in the middle of the page");
            assert!(a.width() >= 30. && a.height() >= 30.);
            let first = w.node("Dense zoom").expect("a picture").rect;
            assert!(first.left() >= page.left(), "{tag}{also}: the pictures leave the page");
            w.save(&format!("91-{tag}{also}-zoom"));
            w.scroll_to(CLOSE, 200.).await;
            w.save(&format!("92-{tag}{also}-window"));
        }
    }
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to(CLOSE, 300.).await;
    let before = w.desk().extra.close_behavior;
    w.click(CLOSE);
    w.wait().await;
    assert_ne!(w.desk().extra.close_behavior, before);
    w.save("93-window-switched");
    w.scroll_to("Check for updates", 500.).await;
    w.save("94-shortcuts");
}
/// Never applies what it enters: that would write to the profile.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn proxy_in_settings() {
    const APPLY: &str = "Apply and reconnect";
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let mut w = Walk::playing(size).await;
        w.go(Route::Settings).await;
        w.scroll_to("Auto", 160.).await;
        w.save(&format!("97-{tag}-proxy-auto"));
        w.click("Auto");
        w.wait().await;
        w.save(&format!("97-{tag}-proxy-types"));
        w.click("SOCKS5");
        w.wait().await;
        w.save(&format!("97-{tag}-proxy-empty"));
        assert!(w.find(APPLY).is_none(), "there is no address yet");
        let volume = w.desk().audio.volume;
        w.click("Host");
        w.tap(Key::Char('m'));
        w.text("m.example.com");
        w.wait().await;
        assert_eq!(w.desk().audio.volume, volume, "M is a letter here");
        for (label, text) in [("Port", "1080"), ("Username", "listener"), ("Password", "secret")] {
            w.click(label);
            w.text(text);
            w.wait().await;
        }
        assert_eq!(w.node("Host").and_then(|n| n.value.clone()).as_deref(), Some("m.example.com"));
        assert!(w.find(APPLY).is_some());
        w.save(&format!("97-{tag}-proxy-filled"));
        // SOCKS4 has no login. What was typed there comes back with SOCKS5.
        w.click("SOCKS5");
        w.wait().await;
        w.click("SOCKS4");
        w.wait().await;
        assert!(w.find("Username").is_none());
        w.save(&format!("97-{tag}-proxy-socks4"));
        w.click("SOCKS4");
        w.wait().await;
        w.click("SOCKS5");
        w.wait().await;
        assert_eq!(w.node("Username").and_then(|n| n.value.clone()).as_deref(), Some("listener"));
        assert!(!w.desk().v.reconnect);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn playback_shortcuts() {
    let mut w = Walk::playing(NORMAL).await;
    let near = |w: &mut Walk, ms: u64| {
        let at = w.desk().audio.position_ms;
        assert!(at.abs_diff(ms) < 200, "{at} instead of {ms}")
    };
    let start = w.desk().audio.position_ms;
    // Faster than the player reports where it is.
    for _ in 0..3 {
        w.key(Key::Right, false, true);
    }
    w.wait().await;
    near(&mut w, start + 15_000);
    w.key(Key::Left, false, true);
    w.wait().await;
    near(&mut w, start + 10_000);
    // A seek by other means in between counts.
    w.key(Key::Right, false, true);
    let line = w.node("Seek").expect("the seek line").rect;
    w.press(vec2(line.center().x, line.center().y));
    w.frames(4);
    tokio::time::sleep(Duration::from_millis(80)).await;
    w.frames(2);
    let middle = w.desk().audio.position_ms;
    w.key(Key::Right, false, true);
    w.wait().await;
    near(&mut w, middle + 5000);
    // In the big player and in full screen, and never out of the song.
    w.desk().expand_player();
    w.wait().await;
    let song = w.desk().audio.now_playing.clone().map(|t| t.uri);
    for _ in 0..60 {
        w.key(Key::Right, false, true);
    }
    w.wait().await;
    let end = w.desk().audio.duration_ms;
    near(&mut w, end - 1000);
    w.tap(Key::F(11));
    w.wait().await;
    for _ in 0..60 {
        w.key(Key::Left, false, true);
    }
    w.wait().await;
    near(&mut w, 0);
    assert_eq!(w.desk().audio.now_playing.clone().map(|t| t.uri), song);
    w.key(Key::Char('s'), true, false);
    w.wait().await;
    assert!(w.desk().audio.shuffle, "Ctrl S in full screen");
    w.tap(Key::Escape);
    w.tap(Key::Escape);
    w.wait().await;
    for mode in [RepeatMode::Context, RepeatMode::Track, RepeatMode::Off] {
        w.key(Key::Char('r'), true, false);
        w.wait().await;
        assert_eq!(w.desk().audio.repeat, mode);
    }
    // A text field keeps its keys.
    w.click("Search");
    w.text("ve");
    w.frames(3);
    let at = w.desk().audio.position_ms;
    w.key(Key::Char('s'), true, false);
    w.key(Key::Char('r'), true, false);
    w.key(Key::Left, false, true);
    w.key(Key::Right, false, true);
    w.wait().await;
    let audio = w.desk().audio.clone();
    assert!(audio.shuffle && audio.repeat == RepeatMode::Off && audio.position_ms == at);
    assert_eq!(w.desk().v.query, "ve");
    w.tap(Key::Escape);
    w.wait().await;
    // A focused slider keeps its plain arrows.
    let volume = w.node("Volume").expect("the volume").id;
    w.host.ctx.set_focus(Some(volume));
    w.tap(Key::Right);
    w.wait().await;
    assert!(w.desk().audio.volume > 0. && w.desk().audio.position_ms == at);
    w.desk().player.set_volume(0.);
    let page = w.desk().route.clone();
    w.go(list("m_rain")).await;
    for (key, route) in [(Key::Left, page), (Key::Right, list("m_rain"))] {
        w.events(&[E::Modifiers(Modifiers { alt: true, ..Default::default() }), E::Key(key)]);
        w.events(&[E::Modifiers(Modifiers::default())]);
        w.wait().await;
        assert_eq!(w.desk().route, route, "{key:?}");
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn icon_of_the_app_in_settings() {
    use crate::icons::{chosen, AppIcon};
    for (_, name) in Skin::ALL {
        for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
            let mut w = Walk::playing(size).await;
            w.adjust().await;
            w.scroll_to("App icon: Midnight", 300.).await;
            for (icon, look) in AppIcon::ALL {
                w.click(&format!("App icon: {look}"));
                w.wait().await;
                assert_eq!((w.desk().extra.icon, chosen()), (icon, icon));
                let nodes: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label.starts_with("App icon: ")).map(|n| n.rect).collect();
                assert!(nodes.len() == 6 && nodes.iter().all(|r| w.host.ctx.screen.contains(r.min) && w.host.ctx.screen.contains(r.max)), "{name} {tag}: {nodes:?}");
            }
            w.click("App icon: Dark");
            w.wait().await;
            w.save(&format!("97-icons-{name}-{tag}"));
            w.go(Route::Settings).await;
            w.desk().v.settings_query = "logo".into();
            w.wait().await;
            assert!(w.node("App icon: Classic").is_some() && w.node("Language").is_none());
            w.click("App icon: Glass");
            w.wait().await;
        }
    }
}
/// From issue 183: what the player and the settings gave no sign of, or could not be told apart.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn controls_answer_to_the_pointer() {
    let mut w = Walk::playing(NORMAL).await;
    let shot = |w: &Walk, a: Rect| {
        let image = image::RgbaImage::from_raw(w.size.0, w.size.1, w.host.pixels()).expect("a full frame");
        image::imageops::crop_imm(&image, a.left() as u32, a.top() as u32, a.width() as u32, a.height() as u32).to_image()
    };
    for name in ["Volume", "Seek", "Remove from Liked Songs"] {
        let bar = w.app.0.v.floating[0];
        let a = w.host.ctx.access_nodes().iter().find(|n| n.label == name && bar.contains(n.rect.center())).unwrap_or_else(|| panic!("no {name:?}")).rect;
        w.at(Vec2::ZERO);
        w.frames(40);
        let still = shot(&w, a);
        w.at(a.center());
        w.frames(40);
        let near = shot(&w, a);
        let changed = still.pixels().zip(near.pixels()).filter(|(a, b)| a.0.iter().zip(&b.0).any(|(a, b)| a.abs_diff(*b) > 24)).count();
        assert!(changed > 30, "{name}: only {changed} pixels change under the pointer");
        w.save(&format!("98-near-{}", name.split(' ').next().unwrap().to_lowercase()));
    }
    w.go(Route::Settings).await;
    for (language, name) in [(i18n::Language::Russian, "Русский"), (i18n::Language::English, "English")] {
        i18n::set(language);
        w.desk().extra.language = Some(language);
        w.wait().await;
        let button = w.node(name).expect("the language").rect;
        w.press(button.center());
        w.wait().await;
        w.save(&format!("98-languages-{name}"));
        w.press(button.center());
        w.wait().await;
        assert_eq!(i18n::current(), language, "a second click in the same place changes nothing");
    }
    css::set_theme(css::parse_css_with_stats(include_str!("../../../../themes/true-black.css")).0, false);
    w.scroll_to("Close button should minimize the Rustify window", 300.).await;
    w.desk().extra.eco = true;
    w.wait().await;
    w.save("98-true-black");
    css::set_theme(Default::default(), false);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_and_debug_info_in_settings() {
    let mut w = Walk::playing(NORMAL).await;
    w.adjust().await;
    w.scroll_to("Library as covers only", 200.).await;
    for quality in [ArtworkQuality::Low, ArtworkQuality::Highest, ArtworkQuality::Default] {
        w.click(quality.label());
        w.wait().await;
        assert_eq!(w.desk().extra.artwork, quality);
        assert!(w.desk().art.idle(), "covers have arrived again");
        w.save(&format!("95-covers-{}", quality.label().to_lowercase()));
    }
    w.go(Route::Settings).await;
    w.scroll_to("Copy debug info", 420.).await;
    w.host.ctx.host_commands.clear();
    w.click("Copy debug info");
    w.frames(12);
    w.save("96-debug-info");
    let copied: Vec<_> = w.host.ctx.host_commands.iter().filter_map(|c| if let rust_glass::context::HostCommand::Copy(s) = c { Some(s.clone()) } else { None }).collect();
    let [text] = &copied[..] else { panic!("copied {} times", copied.len()) };
    assert!(text.starts_with(&format!("**Rustify** {}", debug_info::build())) && text.contains("- RAM: ") && !text.contains("Mira"), "{text}");
}


/// Pages take turns without a flash: on the way it is never brighter than at either end, and one
/// that has to load first comes in bit by bit.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn pages_change_without_a_flash() {
    {
        let tag = "sp";
        for (name, loaded) in [("Recents", true), ("Recents", false), ("Local files", true), ("Daily Mix 2", false), ("Daily Mix 2", true), ("Show all", true)] {
            let mut w = Walk::playing(NORMAL).await;
            w.wait().await;
            if w.find(name).is_none() {
                continue;
            }
            let route = match name {
                "Recents" => Some(Route::Recents(0)),
                "Daily Mix 2" => Some(list("mix1")),
                _ => None,
            };
            if let Some(route) = route.filter(|_| loaded) {
                w.go(route).await;
                w.go(Route::home()).await;
                w.wait().await;
            }
            let left = w.desk().v.library_edge.right() + 30.;
            let body = Rect { min: vec2(left, 130.), max: vec2(NORMAL.0 as f32 - 60., NORMAL.1 as f32 - 120.) };
            let light = |w: &Walk| {
                let (pixels, wide) = (w.host.pixels(), w.size.0 as usize);
                let (mut sum, mut n) = (0u64, 0u64);
                for y in (body.top() as usize..body.bottom() as usize).step_by(2) {
                    for x in (body.left() as usize..body.right() as usize).step_by(2) {
                        let at = (y * wide + x) * 4;
                        sum += pixels[at..at + 3].iter().map(|c| *c as u64).sum::<u64>();
                        n += 3
                    }
                }
                sum as f32 / n as f32
            };
            let p = w.top(name);
            w.at(p);
            w.wait().await;
            let mut seen = vec![light(&w)];
            w.events(&[E::PointerDown]);
            w.events(&[E::PointerUp]);
            for n in 0..260 {
                w.host.step(&mut w.app, 1. / 120., &[]);
                seen.push(light(&w));
                if n < 24 && n % 3 == 0 {
                    w.save(&format!("98-{tag}-{}-{loaded}-{:02}", name.replace(' ', "-"), n));
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            let (first, last) = (seen[0], seen[seen.len() - 1]);
            let most = seen.iter().copied().fold(0., f32::max);
            let least = seen.iter().copied().fold(f32::MAX, f32::min);
            let step = seen.windows(2).map(|s| s[1] - s[0]).fold(0., f32::max);
            println!("{tag} {name} {loaded}: {first:.1} -> {last:.1}, {least:.1}..{most:.1}, step {step:.1}");
            // The cover that flies and the colors of the next page add a little light of their own.
            assert!(most < first.max(last) + 12., "{tag} {name} {loaded}: a flash: {seen:.1?}");
            assert!(loaded || step < (last - least) * 0.4 + 0.6, "{tag} {name} {loaded}: it pops in: {seen:.1?}");
        }
    }
}

/// A menu can be read: hardly anything of the page shows through it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn menus_read_without_blur() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_road")).await;
    w.right_press(vec2(345., 520.));
    w.wait().await;
    w.save("99-menu");
    // The names of the songs below lie under the empty ends of these lines.
    let lines = w.node("Move up").expect("the menu of a song").rect.union(w.node("Move down").expect("its end").rect);
    let (pixels, wide) = (w.host.pixels(), w.size.0 as usize);
    let inside = (lines.top() as usize..lines.bottom() as usize).flat_map(|y| (lines.left() as usize + 145..lines.right() as usize - 40).map(move |x| (x, y)));
    let light = inside.map(|(x, y)| pixels[(y * wide + x) * 4 + 1]).max().unwrap();
    println!("{light}");
    assert!(light < 100, "{light}");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Mix");
    w.wait().await;
    let first = w.top("Transition: Auto");
    w.press(first);
    w.wait().await;
    w.click("EQ");
    w.wait().await;
    w.save("99-mix");
    w.desk().toggle_mix("spotify:playlist:m_road");
    w.wait().await;
}


/// "Show all" sends the covers of a shelf to their places on the page, going back returns them, and
/// lyrics in the big player push the cover aside.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_and_lyrics_move_to_their_places() {
    {
        let tag = "spotify";
        let mut w = Walk::playing(NORMAL).await;
        w.wait().await;
        let all = |w: &Walk, name: &str| {
            let nodes = w.host.ctx.access_nodes();
            nodes.iter().filter(|n| n.label == name && n.rect.left() > 330. && n.rect.width() > 100.).map(|n| n.rect).collect::<Vec<_>>()
        };
        let shelf = all(&w, "Daily Mix 1")[0];
        let p = w.top("Show all");
        w.press(p);
        w.at(Vec2::ZERO);
        for n in 0..5 {
            w.save(&format!("90-all-{tag}-{n}"));
            w.frames(6);
        }
        w.wait().await;
        w.save(&format!("90-all-{tag}-9"));
        let grid = all(&w, "Daily Mix 1")[0];
        assert!(grid.top() < shelf.top() && w.desk().v.flight.is_none(), "{tag}: {shelf:?} {grid:?}");
        w.desk().history_back();
        for n in 0..5 {
            w.save(&format!("91-back-{tag}-{n}"));
            w.frames(6);
        }
        w.wait().await;
        w.save(&format!("91-back-{tag}-9"));
        assert_eq!(all(&w, "Daily Mix 1"), [shelf], "{tag}: the shelf is as it was");
        w.desk().history_forward();
        w.frames(4);
        assert!(w.desk().v.flight.as_ref().is_some_and(|f| !f.back && !f.shelf.tiles.is_empty()), "{tag}");
        w.wait().await;
        assert_eq!(all(&w, "Daily Mix 1"), [grid], "{tag}");
    }
    for (size, tag) in [(NORMAL, "normal"), (SMALL, "small"), (SMALL, "narrow")] {
        let mut w = Walk::playing(size).await;
        if tag == "narrow" {
            // With no room for the cover next to the lyrics.
            w.desk().v.pane = Pane::Queue
        }
        w.desk().expand_player();
        w.wait().await;
        for (way, from) in [("in", 0), ("out", 1)] {
            assert_eq!(w.desk().v.stage.mode, from);
            // The one in the big player, not the tab of the panel.
            let p = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Lyrics").map(|n| n.rect.center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            w.press(p);
            w.at(Vec2::ZERO);
            for n in 0..6 {
                w.save(&format!("92-words-{tag}-{way}-{n}"));
                w.frames(5);
            }
            w.wait().await;
            w.save(&format!("92-words-{tag}-{way}-9"));
        }
    }
}

/// Keys of an action are changed in the settings, and what is pressed then does it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn keys_of_the_listener() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to("Play or pause, Space", 260.).await;
    w.save("93-keys");
    let (muted, route) = (w.desk().audio.volume, w.desk().route.clone());
    w.click("Queue, Q");
    w.wait().await;
    w.save("93-keys-waiting");
    w.events(&[E::Modifiers(Modifiers { alt: true, shift: true, ..Default::default() })]);
    w.save("93-keys-held");
    w.events(&[E::Modifiers(Modifiers::default())]);
    w.tap(Key::Char('m'));
    w.wait().await;
    w.save("93-keys-taken");
    assert_eq!((w.desk().audio.volume, w.desk().v.pane), (muted, Pane::None), "only the keys change");
    assert!(w.node("Queue, M").is_some() && w.node("Mute, No keys").is_some());
    w.tap(Key::Char('q'));
    assert_eq!(w.desk().v.pane, Pane::None);
    w.tap(Key::Char('m'));
    assert_eq!((w.desk().audio.volume, w.desk().v.pane), (muted, Pane::Queue));
    w.desk().v.pane = Pane::None;
    w.wait().await;
    // Esc keeps the keys and closes nothing, a press elsewhere ends the wait too.
    w.click("Lyrics, L");
    w.frames(2);
    w.tap(Key::Escape);
    w.frames(2);
    assert!(w.desk().v.recording.is_none() && w.desk().route == route && w.node("Lyrics, L").is_some());
    w.click("Lyrics, L");
    w.press(vec2(w.page().left() + 2., 300.));
    w.tap(Key::Char('j'));
    assert!(w.node("Lyrics, L").is_some());
    w.click("Lyrics, L");
    w.frames(2);
    w.tap(Key::Backspace);
    w.wait().await;
    assert!(w.node("Lyrics, No keys").is_some());
    w.scroll_to("Default keys", 600.).await;
    w.click("Default keys");
    w.wait().await;
    assert!(w.node("Default keys").is_none() && w.node("Mute, M").is_some() && w.node("Lyrics, L").is_some());
    for size in [SMALL, WIDE] {
        let mut w = Walk::playing(size).await;
        crate::i18n::set(crate::i18n::Language::German);
        w.go(Route::Settings).await;
        w.scroll_to(&format!("{}, {}", tr("Play or pause"), tr("Space")), 200.).await;
        w.save(&format!("93-keys-{}", size.0));
        crate::i18n::set(crate::i18n::Language::English);
    }
}

/// Keys for other windows are a list of their own, which says what the system made of them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn keys_for_other_windows() {
    use crate::hotkeys::{Hotkeys, Status};
    use crate::shortcuts::Action;
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to("Shortcuts in other windows", 200.).await;
    w.save("94-other");
    assert!(w.node("Play or pause, Ctrl+Alt+Shift+Space").is_none() && w.desk().hotkeys.is_none());
    w.click("Shortcuts in other windows");
    w.wait().await;
    w.save("94-other-on");
    assert!(w.node("Play or pause, Ctrl+Alt+Shift+Space").is_some() && w.desk().hotkeys.is_some());

    w.click("Mute, No keys");
    w.frames(2);
    assert!(w.desk().hotkeys.is_none(), "the old keys come here while new ones are pressed");
    w.tap(Key::Char('m'));
    w.frames(3);
    w.save("94-other-more");
    assert!(w.desk().v.recording.is_some(), "a letter alone is for typing");
    w.events(&[E::Modifiers(Modifiers { ctrl: true, command: true, shift: true, ..Default::default() }), E::Place('1'), E::Key(Key::Char('!'))]);
    w.events(&[E::Modifiers(Modifiers::default())]);
    w.wait().await;
    assert!(w.node("Mute, Ctrl+Shift+1").is_some() && w.desk().v.recording.is_none() && w.desk().hotkeys.is_some());
    // The same keys in the window would not get there any more, so they are given up.
    let count = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().filter(|n| n.label == s).count();
    assert_eq!(count(&w, "Next track, Ctrl+→"), 1);
    w.click("Next track, Ctrl+Alt+Shift+→");
    w.key(Key::Right, true, false);
    w.wait().await;
    w.save("94-other-changed");
    assert_eq!((count(&w, "Next track, Ctrl+→"), count(&w, "Next track, No keys")), (1, 1));
    // Both lists go back to what they were.
    for left in [1, 0] {
        w.scroll_to("Default keys", 500.).await;
        w.click("Default keys");
        w.wait().await;
        assert_eq!(count(&w, "Default keys"), left);
    }
    assert!(w.node("Mute, No keys").is_some() && count(&w, "Next track, Ctrl+→") == 1);

    let bound = vec![(Action::GlobalPlay, "Ctrl+Alt+Shift+Space".to_owned()), (Action::GlobalMute, "Meta+M".to_owned())];
    let lines = |w: &Walk| w.node("Mute, No keys").is_some() || w.node("Mute, Meta+M").is_some();
    for (n, (status, shown)) in [
        (Status::Ready { taken: vec![Action::GlobalPlay, Action::GlobalNext] }, true),
        (Status::Desktop(bound), true),
        (Status::Waiting, false),
        (Status::Refused, false),
        (Status::Missing, false),
    ]
    .into_iter()
    .enumerate()
    {
        w.desk().hotkeys = Some(Hotkeys::fake(status));
        w.wait().await;
        w.scroll_to("Shortcuts in other windows", 200.).await;
        w.save(&format!("94-other-status-{n}"));
        assert_eq!(lines(&w), shown, "{n}");
        if n == 1 {
            assert!(w.node("Next track, No keys").is_some());
            w.click("Mute, Meta+M");
            w.wait().await;
            assert!(w.desk().v.recording.is_none(), "they are changed at the desktop");
        }
    }
    w.desk().hotkeys = Some(Hotkeys::fake(Status::Ready { taken: vec![] }));
    for (n, query) in ["mute", "other windows"].into_iter().enumerate() {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        w.save(&format!("94-other-search-{n}"));
        assert!(w.node("Mute, No keys").is_some());
        let switch = w.node("Shortcuts in other windows").is_some_and(|n| n.role == Role::Switch);
        assert_eq!((w.node("Mute, M").is_some(), switch), (n == 0, n == 1));
    }
    for size in [SMALL, WIDE] {
        let mut w = Walk::playing(size).await;
        crate::i18n::set(crate::i18n::Language::Russian);
        w.desk().extra.hotkeys = true;
        w.go(Route::Settings).await;
        w.scroll_to(tr("Shortcuts in other windows"), 200.).await;
        w.desk().hotkeys = Some(Hotkeys::fake(Status::Ready { taken: vec![Action::GlobalLouder] }));
        w.wait().await;
        w.save(&format!("94-other-{}", size.0));
        crate::i18n::set(crate::i18n::Language::English);
    }
}

/// Lines that the search hides leave nothing behind for Tab, pages have titles for screen readers,
/// a folder in a folder keeps its name, and local files open on their own tab.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn what_the_keyboard_and_screen_readers_find() {
    let mut w = Walk::new(NORMAL).await;
    let titles = |w: &Walk| -> Vec<String> { w.host.ctx.access_nodes().iter().filter(|n| n.role == Role::Heading).map(|n| n.label.clone()).collect() };
    w.go(Route::Settings).await;
    assert!(titles(&w).iter().any(|t| t == "Settings") && titles(&w).iter().any(|t| t == "Playback"), "{:?}", titles(&w));
    const OTHER: &str = "Close button should minimize the Rustify window";
    assert!(w.host.ctx.access_nodes().iter().any(|n| n.label == OTHER));
    for query in ["zoom", "proxy", "language", "nothing like this"] {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        w.save(&format!("99-search-{}", query.split(' ').next().unwrap()));
        let nodes = w.host.ctx.access_nodes();
        let away: Vec<_> = nodes.iter().filter(|n| n.rect.left() < -1000. && n.focusable).map(|n| &n.label).collect();
        assert!(away.is_empty(), "{query}: {away:?} are out of sight");
        assert!(nodes.iter().all(|n| n.label != OTHER && n.label != "Reduce motion"));
    }
    w.desk().v.settings_query.clear();

    let (outer, inner) = (Route::Library("spotify:user:mira:folder:trips".into()), Route::Library("spotify:user:mira:folder:drafts".into()));
    w.go(outer.clone()).await;
    let inside = w.desk().pages[&outer].clone();
    w.desk().pages.insert(inner.clone(), inside);
    if let Page::Library(l) = Arc::make_mut(w.desk().pages.get_mut(&outer).unwrap()) {
        l.items.push(LibraryItem { uri: inner.uri().into(), name: "Черновики".into(), kind: LibraryKind::Folder, ..Default::default() });
    }
    w.go(inner).await;
    w.save("99-folder-in-a-folder");
    assert!(titles(&w).iter().any(|t| t == "Черновики"), "{:?}", titles(&w));

    w.desk().v.files_tab = 1;
    w.desk().visit(Route::Files);
    w.wait().await;
    assert!(titles(&w).iter().any(|t| t == "Local files"), "{:?}", titles(&w));
}
/// Never goes back to Rustify's activity: that would connect to Discord.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn discord_activity_in_settings() {
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let mut w = Walk::playing(size).await;
        w.desk().extra.discord = true;
        w.desk().v.own_presence = true;
        w.go(Route::Settings).await;
        w.scroll_to("Share listening activity", 200.).await;
        w.save(&format!("98-{tag}-discord-rustify"));
        w.click("Spotify");
        w.wait().await;
        assert_eq!(w.desk().extra.discord_source, DiscordSource::Spotify);
        assert!(!w.desk().v.own_presence, "a single change counts at once");
        for source in ["Rustify", "Spotify", "Rustify", "Spotify"] {
            w.click(source);
            let v = &w.desk().v;
            assert!(!v.own_presence && v.discord_due.is_some(), "more of them wait for the last one");
        }
        assert!(w.desk().presence.is_none());
        w.save(&format!("98-{tag}-discord-spotify"));
        w.desk().extra.no_connect = true;
        w.wait().await;
        w.save(&format!("98-{tag}-discord-no-connect"));
    }
}

/// The search of the library opens in the line with its name and goes back the same way. The order
/// stays where it is, works on what was found, and the list does not move.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn library_search_opens_in_its_line() {
    for (size, ppp, width, tag) in [(NORMAL, 1., 0., "usual"), ((1500, 900), 1.25, 0., "125"), (NORMAL, 1., 420., "wide"), (SMALL, 1., 0., "low")] {
        let mut w = Walk::scaled(size, ppp).await;
        w.desk().extra.library_width = width;
        if tag == "low" {
            w.desk().fold_library(false)
        }
        w.wait().await;
        let place = |w: &Walk, label: &str| {
            let edge = w.desk_ref().v.library_edge.right();
            w.host.ctx.access_nodes().iter().filter(|n| n.label == label && n.rect.right() <= edge).map(|n| n.rect).max_by(|a, b| a.top().total_cmp(&b.top()))
        };
        let still = |w: &Walk| ["Sort and view", "Create playlist or folder", "Albums"].map(|n| place(w, n));
        let (rest, name) = (still(&w), place(&w, "Library").expect("the name"));
        let start = place(&w, "Search in Library").expect("the magnifier");
        assert!(rest.iter().all(|r| r.is_some()), "{tag}: {rest:?}");
        w.press(start.center());
        // The field takes what is typed long before it is all there.
        w.frames(1);
        w.text("v");
        let mut last = start.left();
        for n in 0..36 {
            w.frames(1);
            let cross = place(&w, "Cancel search").expect("the cross").left();
            assert!(cross <= last && still(&w) == rest, "{tag} {n}: {cross} after {last}, {:?}", still(&w));
            last = cross;
            if n % 4 == 1 && n < 24 {
                w.save(&format!("94-find-{tag}-{:02}", n))
            }
        }
        w.text("era");
        w.wait().await;
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("94-find-{tag}-30"));
        let field = place(&w, "Library search").expect("the field");
        let cross = place(&w, "Cancel search").unwrap();
        assert!(cross.left() < name.left() + 12. && field.left() > cross.right() && field.right() < rest[0].unwrap().left(), "{tag}: {cross:?} {field:?}");
        assert!(name.top() <= field.top() && field.bottom() <= name.bottom() && place(&w, "Library").is_none(), "{tag}: in the line, in place of the name");
        assert_eq!(w.desk().v.library_query, "vera");
        // The order works on what was found.
        w.desk().v.library_query = "r".into();
        let mut found = Vec::new();
        for sort in [LibrarySort::Name, LibrarySort::Recents] {
            w.desk().extra.library_sort = sort;
            w.frames(2);
            found.push(w.desk().found(false).unwrap().iter().map(|i| i.name.clone()).collect::<Vec<_>>())
        }
        assert!(found[0].len() > 1 && found[0].len() == found[1].len() && found[0] != found[1], "{found:?}");
        w.desk().v.library_query = "vera".into();
        w.press(rest[0].unwrap().center());
        w.wait().await;
        w.save(&format!("94-find-{tag}-31"));
        assert!(w.node("Creator").is_some() && w.desk().v.library_search, "{tag}");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.library_search, "Escape closes the menu first");
        w.press(cross.center());
        for n in 0..36 {
            w.frames(1);
            assert!(still(&w) == rest, "{tag} {n}");
            if n % 4 == 1 && n < 24 {
                w.save(&format!("95-back-{tag}-{:02}", n))
            }
        }
        w.wait().await;
        assert_eq!((place(&w, "Search in Library"), place(&w, "Library"), place(&w, "Library search")), (Some(start), Some(name), None), "{tag}: all as before");
        assert!(w.desk().v.library_query.is_empty() && w.host.ctx.key_focus().is_none() && w.desk().found(false).unwrap().len() > 10);
        // Turned around on the way.
        w.press(start.center());
        w.frames(6);
        w.tap(Key::Escape);
        w.wait().await;
        assert_eq!(place(&w, "Search in Library"), Some(start), "{tag}");
        assert_eq!(w.uri(), Route::home().uri(), "{tag}: the page is left alone")
    }
}
/// The search of the library keeps its magnifier on the left and stays where it is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_library_search_opens_in_its_line() {
    for (width, tag) in [(0., "usual"), (420., "wide"), (280., "narrow")] {
        let mut w = Walk::new(NORMAL).await;
        w.desk().extra.library_width = width;
        w.at(Vec2::ZERO);
        w.wait().await;
        let place = |w: &Walk, label: &str| {
            let edge = w.desk_ref().v.library_edge.right();
            w.host.ctx.access_nodes().iter().find(|n| n.label == label && n.rect.right() <= edge).map(|n| n.rect)
        };
        let start = place(&w, "Search in Library").expect("the magnifier");
        let sort = place(&w, "Sort and view").expect("the order");
        w.press(start.center());
        w.frames(1);
        w.text("v");
        let mut last = 0.;
        for n in 0..36 {
            w.frames(1);
            assert_eq!(place(&w, "Cancel search"), Some(start), "{tag}: the cross stays where the magnifier was");
            let field = place(&w, "Library search").expect("the field").width();
            assert!(field >= last, "{tag} {n}: {field} after {last}");
            last = field;
            if n % 4 == 1 && n < 24 {
                w.save(&format!("96-find-{tag}-{n:02}"))
            }
        }
        w.text("era");
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("96-find-{tag}-30"));
        let (field, now) = (place(&w, "Library search").unwrap(), place(&w, "Sort and view").unwrap());
        assert!(field.left() > start.right() && field.right() < now.left() && now.right() == sort.right(), "{tag}: {field:?} {now:?}");
        assert!(w.desk().v.library_query == "vera" && w.shelf().len() >= 2);
        w.press(start.center());
        for n in 0..36 {
            w.frames(1);
            if n % 4 == 1 && n < 24 {
                w.save(&format!("97-back-{tag}-{n:02}"))
            }
        }
        w.wait().await;
        assert_eq!((place(&w, "Search in Library"), place(&w, "Sort and view"), place(&w, "Library search")), (Some(start), Some(sort), None), "{tag}: all as before");
        assert!(w.desk().v.library_query.is_empty() && w.host.ctx.key_focus().is_none());
    }
}
/// Themes are tried, removed, written and dropped on the window. All of it happens in the folder of
/// the made-up profile.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn themes_are_a_page() {
    let folder = user_data::data_dir().join("themes");
    let _ = std::fs::remove_dir_all(&folder);
    let mut w = Walk::playing((1340, 1100)).await;
    w.desk().extra.theme = None;
    w.desk().extra.theme_settings.clear();
    w.desk().extra.shapes.clear();
    w.click("Themes");
    w.wait().await;
    w.save("63-themes");
    let label = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == s);
    assert!(w.desk().route == Route::Themes && label(&w, "Spotify"));
    // The page of a theme has pictures, the author and the days.
    w.click("Spotify");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("spotify".into()) && !label(&w, "Open file") && !label(&w, "Use theme"));
    w.save("63-theme-page");
    if label(&w, "Next picture") {
        w.click("Next picture");
        w.wait().await;
        w.save("63-theme-page-next");
        w.click("Picture 1");
        w.wait().await;
    }
    w.scroll_to("Davidonchik", 600.).await;
    w.save("63-theme-page-below");
    w.scroll_up().await;
    w.go(Route::Themes).await;
    // The button on the picture wears a theme at once.
    let usual = css::active();
    let card = w.node("Spotify").unwrap().rect;
    w.at(card.center());
    w.frames(40);
    w.save("63-themes-over");
    i18n::set(i18n::Language::Russian);
    w.frames(40);
    w.save("63-themes-over-ru");
    i18n::set(i18n::Language::English);
    w.frames(40);
    // The theme of the app is the one in use, so its card leads to its settings.
    assert!(label(&w, "Theme settings") && !label(&w, "Use “Spotify”"));
    w.save("63-themes-spotify");
    // A color theme needs one press, and its colors come slowly.
    w.scroll_to("Nord", 700.).await;
    w.click("Nord");
    w.frames(5);
    let between = css::active();
    w.wait().await;
    let nord = css::active();
    assert!(w.desk().route == Route::Themes && nord.accent != usual.accent && between.accent != nord.accent);
    assert!(folder.join("nord.css").is_file() && w.desk().extra.theme.as_deref() == Some("nord"));
    w.save("63-themes-nord");
    w.go(list("m_rain")).await;
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("63-themes-nord-queue");
    w.desk().v.pane = Pane::None;
    w.go(Route::Themes).await;
    // Only those that are here.
    w.scroll_to("Color themes", 300.).await;
    w.click("Installed");
    w.wait().await;
    assert!(!label(&w, "Dracula") && label(&w, "Nord") && label(&w, "New color theme"));
    // Its page is behind the dots.
    let tile = w.node("Nord").unwrap().rect;
    w.at(tile.center());
    w.frames(40);
    w.save("63-themes-colors-over");
    w.click("About this theme");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("nord".into()));
    w.save("63-theme-page-colors");
    w.click("Remove theme");
    w.wait().await;
    assert!(!folder.join("nord.css").exists() && w.desk().extra.theme.is_none());
    assert!(label(&w, "Use theme") && !label(&w, "Open file"), "it can be had again");
    w.save("63-theme-page-use");
    w.click("Use theme");
    w.wait().await;
    w.go(Route::Themes).await;
    w.scroll_to("Color themes", 300.).await;
    w.click("All");
    w.wait().await;
    // The shape of the theme in use is changed on the other tab. Its card and its page lead there. There is
    // no other theme because of that.
    w.scroll_up().await;
    let card = w.node("Spotify").unwrap().rect;
    w.at(card.center());
    w.frames(40);
    w.save("63-themes-over-worn");
    w.click("Theme settings");
    w.wait().await;
    assert!(w.desk().route == Route::Themes && w.desk().themes.adjusting && !label(&w, "Nord"));
    w.save("63-appearance");
    w.click("Themes");
    w.wait().await;
    assert!(!w.desk().themes.adjusting && label(&w, "Spotify"));
    w.click("Spotify");
    w.wait().await;
    w.click("Theme settings");
    w.wait().await;
    assert!(w.desk().route == Route::Themes && w.desk().themes.adjusting);
    w.scroll_to("Corners of the panels", 400.).await;
    w.save("63-theme-shape");
    let slide = |w: &mut Walk, name: &str, part: f32| {
        let slider = w.host.ctx.access_nodes().iter().rev().find(|n| n.label == name && n.rect.width() > 60.).map(|n| n.rect).expect("a slider");
        w.press(vec2(slider.left() + slider.width() * part, slider.center().y));
    };
    slide(&mut w, "Corners of the panels", 0.05);
    slide(&mut w, "Height of a song", 0.8);
    w.wait().await;
    let look = w.desk().look;
    let kept = w.desk().extra.shapes["spotify"].clone();
    assert!(look.radius < 6. && look.row > 60. && kept["--radius"] == look.radius && kept["--row-height"] == look.row && kept.len() == 2, "{kept:?}");
    w.save("63-theme-shape-changed");
    for (name, route, pane) in [("list", list("m_rain"), Pane::Queue), ("home", Route::home(), Pane::None), ("settings", Route::Settings, Pane::None)] {
        w.go(route).await;
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(&format!("63-own-{name}"));
        w.desk().v.pane = Pane::None;
    }
    // The tab has the settings of the Spotify design.
    w.adjust().await;
    assert!(label(&w, "Color from the cover") && !label(&w, "Refraction") && !label(&w, "Blurred artwork"));
    w.scroll_up().await;
    w.save("63-appearance-spotify");
    slide(&mut w, "Color from the cover", 0.02);
    w.wait().await;
    assert!(w.desk().extra.theme_number("cover-color") < 8.);
    w.scroll_to("Reset theme settings", 600.).await;
    w.go(list("m_rain")).await;
    w.save("63-spotify-without-color");
    w.adjust().await;
    // The zoom level further down has a button with that name too.
    let reset = w.top("Reset");
    w.press(reset);
    w.wait().await;
    assert_eq!(w.desk().extra.theme_number("cover-color"), 100.);
    w.scroll_to("Corners of the panels", 400.).await;
    for _ in 0..2 {
        let reset = w.top("Reset");
        w.press(reset);
        w.wait().await;
    }
    assert!(w.desk().look == Look::usual(Skin::Spotify) && w.desk().extra.shapes["spotify"].is_empty());
    // A color theme of the listener's own begins with the colors that are shown, and is changed on its page.
    w.scroll_up().await;
    w.click("Themes");
    w.wait().await;
    w.scroll_to("Open folder", 500.).await;
    assert!(w.host.ctx.access_nodes().iter().filter(|n| n.label == "Open folder").count() == 1 && label(&w, "Open file"));
    w.save("63-themes-below");
    i18n::set(i18n::Language::Russian);
    w.frames(40);
    w.save("63-themes-below-ru");
    w.scroll_up().await;
    w.save("63-themes-ru");
    i18n::set(i18n::Language::English);
    w.frames(40);
    w.scroll_to("New color theme", 400.).await;
    w.click("New color theme");
    w.wait().await;
    let mine = folder.join("my-colors.css");
    let text = std::fs::read_to_string(&mine).expect("a file to write in");
    assert!(w.desk().route == Route::Theme("my-colors".into()) && w.desk().extra.theme.as_deref() == Some("my-colors"));
    assert!(css::active().accent == nord.accent && label(&w, "Suggest for everyone") && label(&w, "Open file"));
    w.save("63-theme-page-new");
    // As long as it is as it began there is no second one.
    w.go(Route::Themes).await;
    w.scroll_to("New color theme", 400.).await;
    w.click("New color theme");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("my-colors".into()) && !folder.join("my-colors-2.css").exists());
    w.scroll_to("Accent", 400.).await;
    w.save("63-theme-editor-colors");
    // The app follows the file, and says what is wrong with it. An empty one is still being written.
    w.scroll_up().await;
    let orange = format!("{text}\n:root {{ --accent: #ff8800; }}\n");
    std::fs::write(&mine, format!("{orange}\n:root {{ --shadow: 3px; --radius: 4px; --muted: #444444 }}\n")).unwrap();
    for _ in 0..3 {
        w.wait().await;
    }
    assert!(css::active().accent == Some(Color::hex(0xff8800)) && w.desk().look == Look::usual(Skin::Spotify), "only its colors count");
    w.save("63-theme-page-faults");
    for content in ["", &orange] {
        std::fs::write(&mine, content).unwrap();
        for _ in 0..3 {
            w.wait().await;
        }
        assert_eq!(css::active().accent, Some(Color::hex(0xff8800)));
    }
    w.save("63-theme-page-own");
    // Its card has a way to its page.
    w.go(Route::Themes).await;
    w.scroll_to("My colors", 400.).await;
    w.save("63-themes-own");
    w.click("Dracula");
    w.wait().await;
    assert!(css::active().accent != Some(Color::hex(0xff8800)) && w.desk().route == Route::Themes);
    w.click("Default");
    w.wait().await;
    assert!(w.desk().extra.theme.is_none() && css::active().accent == usual.accent);
    w.click("My colors");
    w.wait().await;
    w.click("Change colors");
    w.wait().await;
    w.click("Remove theme");
    w.wait().await;
    assert!(!mine.exists() && folder.join("removed/my-colors.css").is_file(), "work of one's own is kept");
    assert!(w.desk().route == Route::Themes && w.desk().extra.theme.is_none());
    w.wait().await;
    // A file from anywhere. Its name may be that of an official theme.
    let dropped = std::env::temp_dir().join(format!("rustify-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dropped).unwrap();
    let file = dropped.join("Spotify.css");
    std::fs::write(&file, "/** @name Rainy Night */\n:root { --accent: #88aaff; --bg-top: #101828; --bg-bottom: #080c14 }").unwrap();
    {
        let Walk { app, host, .. } = &mut w;
        app.0.add_theme(&mut host.ctx, &file);
    }
    w.wait().await;
    assert!(css::active().accent == Some(Color::hex(0x88aaff)) && w.desk().extra.theme.as_deref() == Some("spotify-2"));
    // One for a newer Rustify changes nothing. The same file with a byte order mark is still the same.
    let file = dropped.join("ivy.css");
    let drop = |w: &mut Walk, css: &str| {
        std::fs::write(&file, css).unwrap();
        let Walk { app, host, .. } = w;
        app.0.add_theme(&mut host.ctx, &file);
    };
    drop(&mut w, "/** @name Ivy\n * @needs 99.0.0 */\n:root { --accent: #22ff44 }");
    w.wait().await;
    assert!(css::active().accent == Some(Color::hex(0x88aaff)) && !folder.join("ivy.css").exists());
    w.save("63-themes-too-new");
    for _ in 0..2 {
        drop(&mut w, "\u{feff}/** @name Ivy */\r\n:root { --accent: #22ff44 }");
        w.wait().await;
        assert!(css::active().accent == Some(Color::hex(0x22ff44)) && w.desk().extra.theme.as_deref() == Some("ivy"));
    }
    assert!(!folder.join("ivy-2.css").exists());
    // What once was a theme of somebody else brings its colors, and only those.
    drop(&mut w, "/** @name Ivy\n * @base spotify\n * @colors nord */\n:root { --radius: 3px }");
    w.wait().await;
    assert!(w.desk().extra.theme.as_deref() == Some("ivy-2") && css::active().accent == nord.accent);
    assert!(w.desk().look == Look::usual(Skin::Spotify));
    drop(&mut w, "/** @name Sharp\n * @base spotify */\n:root { --radius: 3px }");
    w.wait().await;
    assert!(w.desk().extra.theme.as_deref() == Some("ivy-2") && !folder.join("ivy-3.css").exists(), "there is no color in it");
    let _ = std::fs::remove_dir_all(&dropped);
    // A new color theme changes nothing by itself.
    let shown = css::active();
    w.desk().v.pane = Pane::None;
    w.go(Route::Themes).await;
    w.scroll_to("New color theme", 700.).await;
    w.click("New color theme");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("my-colors".into()) && css::active() == shown, "{}", std::fs::read_to_string(folder.join("my-colors.css")).unwrap());
    assert!(label(&w, "Suggest for everyone"));
    w.app.0.use_theme_named(&mut w.host.ctx, "spotify-2");
    w.wait().await;
    assert_eq!(css::active().accent, Some(Color::hex(0x88aaff)));
    w.go(Route::home()).await;
    w.click("Themes");
    w.wait().await;
    assert!(w.desk().route == Route::Themes, "the button of the bar above");
    w.save("63-themes-spotify-own");
    // The settings know the way.
    w.go(Route::Settings).await;
    for (query, there) in [("skin", "Themes"), ("css", "Custom CSS (hot-reload)")] {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        let page = w.page();
        assert!(w.host.ctx.access_nodes().iter().any(|n| n.label == there && n.rect.top() > page.bottom()), "{query} finds {there}");
        w.save(&format!("63-themes-in-settings-{query}"));
    }
    w.desk().v.settings_query.clear();
    // The file is gone: the usual colors come back.
    std::fs::remove_file(folder.join("spotify-2.css")).unwrap();
    w.host.settle(&mut w.app, 4.);
    assert!(w.desk().extra.theme.is_none());
    let mut w = Walk::playing(SMALL).await;
    w.adjust().await;
    w.save("63-appearance-small");
    w.click("Themes");
    w.wait().await;
    w.save("63-themes-small");
    w.scroll_to("New color theme", 300.).await;
    w.save("63-themes-small-below");
    w.go(Route::Theme("spotify".into())).await;
    w.save("63-theme-page-small");
    let _ = std::fs::remove_dir_all(&folder);
    css::set_theme(Default::default(), false);
}
/// The pictures of the gallery: a playlist, Home, an artist and the lyrics in every theme. The Themes
/// workflow publishes them. `LAB_OUT` gets `pictures/<theme>/<number>.jpg`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn pictures_of_the_themes() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let files = std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "css"));
    let mut themes: Vec<_> = files.filter(|p| std::fs::read_to_string(p).unwrap().contains("@base")).map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned()).collect();
    themes.sort();
    let mut w = Walk::scaled((1280, 800), 1.15).await;
    w.play("water", 1, 74_000, true).await;
    w.go(Route::Themes).await;
    for id in &themes {
        w.app.0.use_theme_named(&mut w.host.ctx, id);
        // A background is part of the theme here. Without one the cover is seen as always.
        let views = vec![(list("m_rain"), Pane::None), (Route::home(), Pane::None), (Route::item("spotify:artist:juno"), Pane::Queue), (Route::home(), Pane::Lyrics)];
        for (n, (route, pane)) in views.into_iter().enumerate() {
            w.desk().extra.appearance = Appearance::Dark;
            w.go(route.clone()).await;
            if let Some(Page::List(l)) = w.desk().pages.get_mut(&route).map(Arc::make_mut) {
                l.made_for.clear()
            }
            w.desk().v.pane = pane;
            w.at(Vec2::ZERO);
            w.wait().await;
            w.host.settle(&mut w.app, 1.);
            let folder = w.out.join("pictures").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            let image = image::RgbaImage::from_raw(w.size.0, w.size.1, w.host.pixels()).expect("a full frame");
            let mut file = std::io::BufWriter::new(std::fs::File::create(folder.join(format!("{}.jpg", n + 1))).unwrap());
            image::DynamicImage::from(image).to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 88)).unwrap();
            w.desk().v.pane = Pane::None;
        }
        w.desk().extra.appearance = Default::default();
    }
    css::set_theme(Default::default(), false);
}
/// Songs that share a word in their names are no list to listen to: the other results of a search
/// stay out of the queue, wherever on its page the song was pressed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_from_the_search_comes_alone() {
    let mut w = Walk::new(NORMAL).await;
    w.go(Route::Search("vera".into())).await;
    let page = w.desk().pages[&Route::Search("vera".into())].clone();
    let Page::Search(found) = page.as_ref() else { panic!("results") };
    assert!(found.tracks.len() > 3 && page.playback().is_none());
    for filter in [0, 1] {
        w.desk().v.search_filter = filter;
        // The second song has the name of its album, which is on the page too.
        for song in [&found.tracks[0], &found.tracks[2]] {
            w.wait().await;
            let row = w.host.ctx.access_nodes().iter().find(|n| n.label.contains(&song.title) && n.rect.left() > 330. && n.rect.height() > 30.).expect("a row").rect;
            // The album in the middle of the row is a link.
            w.press(vec2(row.left() + 300., row.center().y));
            w.wait().await;
            let audio = w.desk().audio.clone();
            assert_eq!(audio.now_playing.as_ref().map(|t| &t.uri), Some(&song.uri), "filter {filter}");
            let next: Vec<_> = audio.upcoming.iter().map(|i| i.track.title.clone()).collect();
            assert!(next.is_empty() && audio.context_uri.is_empty(), "{next:?} would follow");
            assert_eq!(audio.context_label, song.title);
        }
    }
}
/// Back and forward are two halves of one button, and Home stands next to the search.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_line_above_the_page() {
    let mut w = Walk::scaled((1500, 900), 1.5).await;
    let (back, forward) = (w.node("Back").is_none(), w.node("Forward").is_none());
    assert!(back && forward, "there is nowhere to go yet");
    w.go(list("m_rain")).await;
    w.go(Route::item("spotify:artist:juno")).await;
    w.desk().history_back();
    w.wait().await;
    let [back, forward, home, field] = ["Back", "Forward", "Home", "Search"].map(|n| {
        let all = w.host.ctx.access_nodes().iter().filter(|x| x.label == n && x.rect.top() < 70.);
        all.map(|x| x.rect).max_by(|a, b| a.left().total_cmp(&b.left())).unwrap_or_else(|| panic!("no {n:?} above the page"))
    });
    assert!(back.right() == forward.left() && back.width() == forward.width(), "{back:?} {forward:?}");
    assert!(forward.right() < home.left() && home.right() < field.left() && field.left() - home.right() < 16., "{home:?} {field:?}");
    assert!(w.host.ctx.access_nodes().iter().filter(|x| x.label == "Home").count() == 1, "it left the panel");
    w.at(vec2(700., 500.));
    w.frames(30);
    w.save("62-line-rest");
    w.at(back.center());
    w.frames(30);
    w.save("62-line-back");
    w.at(forward.center());
    for n in 0..8 {
        w.frames(2);
        w.save(&format!("62-line-flows-{n}"))
    }
    w.frames(20);
    w.save("62-line-forward");
    w.at(back.center());
    w.events(&[E::PointerDown]);
    for n in 0..4 {
        w.frames(4);
        w.save(&format!("62-line-press-{n}"))
    }
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert_eq!(w.uri(), Route::home().uri(), "one step back from the playlist");
    w.save("62-line-home");
    assert!(w.host.ctx.access_nodes().iter().all(|x| x.label != "Back"));
    w.press(forward.center());
    w.wait().await;
    assert_eq!(w.uri(), "spotify:playlist:m_rain");
    w.at(home.center());
    w.events(&[E::PointerDown]);
    w.frames(12);
    w.save("62-line-home-held");
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert_eq!(w.uri(), Route::home().uri());
    // The narrowest page there is.
    let mut w = Walk::playing(SMALL).await;
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("62-line-small");
    let field = w.desk().v.search_rect;
    assert!(field.width() > 90., "{field:?}");
}
/// The buttons of the dialogs, at rest and under the finger. Red is for what cannot be undone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn dialogs_have_buttons_of_their_kind() {
    {
        let tag = "spotify";
        let mut w = Walk::playing(NORMAL).await;
        let edit = Menu::Edit { uri: String::new(), name: "Road trip".into(), desc: String::new(), folder: false };
        for (menu, name, sure) in [
            (Menu::Logout, "sign-out", "Sign out"),
            (Menu::Delete("spotify:playlist:m_road".into(), "Дорога домой".into()), "delete", "Delete"),
            (Menu::Clear, "clear", "Clear"),
            (edit, "create", "Create"),
        ] {
            w.at(Vec2::ZERO);
            w.app.0.popup(&mut w.host.ctx, menu);
            w.wait().await;
            w.save(&format!("59-{tag}-{name}"));
            let [cancel, sure] = ["Cancel", sure].map(|n| w.node(n).unwrap_or_else(|| panic!("{tag} {name}: no {n:?}")).rect);
            assert!((cancel.center().y - sure.center().y).abs() < 0.6 && !cancel.intersects(&sure), "{tag} {name}: side by side");
            // Held a little off the middle, which stretches it. Let go outside, nothing happens.
            w.at(sure.center());
            w.events(&[E::PointerDown]);
            w.at(sure.center() + vec2(12., 3.));
            w.frames(14);
            w.save(&format!("59-{tag}-{name}-held"));
            w.at(vec2(4., 300.));
            w.events(&[E::PointerUp]);
            w.frames(2);
            assert!(w.desk().v.menu.is_some(), "{tag} {name}: still open");
            w.press(cancel.center());
            w.wait().await;
            assert!(w.desk().v.menu.is_none(), "{tag} {name}: closed");
        }
    }
}
/// The recent searches end above the player, whose DJ button takes their place with one press.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn recent_searches_and_the_dj_share_the_window() {
    {
        let tag = "spotify";
        for size in [(900, 640), NORMAL, (1900, 1000)] {
            let mut w = Walk::playing(size).await;
            let tag = format!("{tag}-{}", size.0);
            for count in [2, 14] {
                w.desk().extra.local_recent = fixture::all_tracks()[..count].iter().map(recent_item_from_track).collect();
                w.key(Key::Char('k'), true, false);
                w.wait().await;
                w.save(&format!("58-{tag}-recent-{count}"));
                let (end, bar) = (w.node("Browse categories").expect("the list is open").rect, w.desk().v.floating[0]);
                assert!(end.bottom() + 12. <= bar.top(), "{tag}: {end:?} {bar:?}");
                assert!(end.bottom() < size.1 as f32 * 0.8, "{tag}: it leaves some of the page in sight, {end:?}");
                if count == 2 {
                    w.tap(Key::Escape);
                    w.wait().await;
                }
            }
            let dj = w.find("Spotify DJ").expect("the DJ button");
            assert!(w.desk().v.floating[0].contains(dj), "{tag}: it is in the player");
            w.press(dj);
            w.wait().await;
            w.save(&format!("58-{tag}-dj"));
            let (b, bar) = (w.desk().dj.bounds, w.desk().v.floating[0]);
            assert!(!w.desk().v.search_history_open);
            assert!(w.desk().dj.open && b.bottom() <= bar.top() && b.top() >= 0., "{tag}: {b:?} {bar:?}");
            w.key(Key::Char('k'), true, false);
            w.wait().await;
            assert!(!w.desk().dj.open && w.desk().v.search_history_open, "{tag}: the search takes its place");
        }
    }
}
/// Next to the search a name slides out over the buttons behind it, and they are still found below it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn names_slide_out_next_to_the_search() {
    const PLACES: [&str; 3] = ["Themes", "Recents", "Local files"];
    for (size, tag) in [((760, 540), "small"), (NORMAL, "normal"), (WIDE, "wide")] {
        let mut w = Walk::playing(size).await;
        w.wait().await;
        assert!(w.node("Mini player").is_none() && w.node("Full screen").is_none(), "{tag}: they are in the menu");
        let places = |w: &Walk| PLACES.map(|name| w.node(name).unwrap_or_else(|| panic!("{tag}: no {name:?}")).rect);
        let before = places(&w);
        let field = w.desk().v.search_rect;
        assert!(field.right() < before[0].left() && before.is_sorted_by(|a, b| (a.right() - b.left()).abs() < 0.01), "{tag}: {field:?} {before:?}");
        assert!(before.iter().all(|b| b.height() == 64. && b.width() == 58.), "{tag}: {before:?}");
        assert!(before[2].right() < w.node("Profile and settings").unwrap().rect.left(), "{tag}: {before:?}");
        w.save(&format!("64-{tag}-rest"));
        for (n, a) in before.iter().enumerate() {
            w.at(a.center());
            w.frames(7);
            w.save(&format!("64-{tag}-{n}-comes"));
            w.frames(50);
            w.save(&format!("64-{tag}-{n}-there"));
            assert_eq!(places(&w), before, "{tag}: nothing moves");
            // It goes as softly as it came: no frame takes much of it, least of all the last ones.
            let spot = (a.center() - vec2(18., 0.)) * w.host.ctx.pixels_per_point;
            let ground = |w: &Walk| w.host.pixels()[(spot.y as usize * w.size.0 as usize + spot.x as usize) * 4] as i32;
            let mut seen = vec![ground(&w)];
            w.at(vec2(before[0].left() - 300., 300.));
            for frame in 0..60 {
                seen.push(ground(&w));
                if frame % 4 == 0 && frame < 28 {
                    w.save(&format!("64-{tag}-{n}-goes-{:02}", frame));
                }
                w.frames(1);
            }
            let (from, to) = (seen[0], seen[60]);
            let most = seen.windows(2).map(|s| (s[0] - s[1]).abs()).max().unwrap();
            assert!(from - to > 20 && most * 6 <= from - to, "{tag} {n}: {most} at once, {seen:?}");
        }
        for (n, route) in [(0, Route::Themes), (1, Route::Recents(0)), (2, Route::Files)] {
            // From the button before it, whose name lies over this one, and no further than its corner.
            w.at(before[n.max(1) - 1].center());
            w.frames(50);
            w.press(before[n].min + vec2(0.5, 0.5));
            w.wait().await;
            assert_eq!(w.desk().route, route, "{tag}");
        }
    }
}
/// A panel next to the page leaves what is on the page where it is, whatever the scale.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_panel_does_not_move_the_page() {
    for ppp in [1., 1.09, 1.1, 1.25] {
        let mut w = Walk::scaled((1500, 900), ppp).await;
        w.play("water", 1, 74_000, true).await;
        for (route, name) in [(Route::home(), "Daily Mix 1"), (list("kitchen"), "The Other Shore"), (Route::Search("water".into()), "All")] {
            w.go(route).await;
            for n in 0..20 {
                w.desk().extra.library_width = 281. + n as f32 * 0.7;
                let [closed, open] = [Pane::None, Pane::Details].map(|pane| {
                    w.desk().v.pane = pane;
                    w.frames(4);
                    let page = w.desk().v.library_edge.right();
                    let all = w.host.ctx.access_nodes().iter().filter(|n| n.label == name && n.rect.left() > page);
                    all.map(|n| n.rect.left()).reduce(f32::min).unwrap_or_else(|| panic!("no widget named {name:?}"))
                });
                assert!((closed - open).abs() < 0.05, "{name} at {ppp}, library {n}: {closed} {open}");
            }
        }
    }
}
/// The cover of a card lands where the page has it, also when the page comes late, and nothing
/// about it changes at once after that.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_land_without_a_jolt() {
    for ppp in [1., 1.09] {
        for name in ["Daily Mix 3", "Juno Vale"] {
            let mut w = Walk::scaled((1500, 1000), ppp).await;
            w.wait().await;
            let p = w.host.ctx.access_nodes().iter().find(|n| n.label == name && n.rect.left() > 330.).expect("a card").rect.center();
            w.press(p);
            w.at(Vec2::ZERO);
            let (mut old, mut landed): (Vec<u8>, _) = (Vec::new(), 0);
            for n in 0..90 {
                w.frames(1);
                tokio::time::sleep(Duration::from_millis(12)).await;
                let v = &w.desk_ref().v;
                let Some(hero) = v.hero_current.as_ref().map(|h| h.1) else { continue };
                if let Some(to) = v.cover_morph.as_ref().map(|m| m.to) {
                    assert!((hero.min - to.min).length() < 0.01 && (hero.size() - to.size()).length() < 0.01, "{ppp} {name}: {hero:?} {to:?}");
                }
                let now = w.host.pixels();
                // Within the circle of an artist too.
                let a = Rect::from_center_size(hero.center() * ppp, hero.size() * ppp * 0.7);
                let (x, y) = (a.left() as usize..a.right() as usize, a.top() as usize..a.bottom() as usize);
                let width = w.size.0 as usize;
                let most = y.flat_map(|y| x.clone().map(move |x| (y * width + x) * 4)).filter(|_| !old.is_empty()).map(|i| (0..3).map(|c| now[i + c].abs_diff(old[i + c])).max().unwrap()).max();
                old = now;
                // The page is there and the cover has flown for longer than it takes.
                landed += 1;
                if landed > 18 {
                    assert!(most.unwrap_or(0) < 40, "{ppp} {name}, frame {n}: a jump of {most:?}")
                }
            }
            assert!(landed > 40 && w.desk().v.cover_morph.is_none(), "{ppp} {name}: {landed}")
        }
    }
}
/// The lyrics of the big player are in their place from the first frame to the last, at the line
/// that is sung, however the rest moves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_stay_while_the_player_moves() {
    for (full, size) in [(true, NORMAL), (false, SMALL)] {
        let mut w = Walk::playing(size).await;
        if full { w.desk().full_screen() } else { w.desk().expand_player() }
        w.wait().await;
        let lines = ["It's a long wa", "A long way dow", "I count the st", "And start agai", "Your coat stil", "The kettle cli", "I leave the ha", "The road is th", "The river does"];
        let words = |w: &Walk| {
            let all = w.host.ctx.access_nodes().iter().filter_map(|n| Some((lines.iter().position(|l| n.label.starts_with(l))?, n.rect)));
            all.map(|(n, r)| (n, (r.left() * 50.).round() as i32, (r.top() * 50.).round() as i32)).collect::<Vec<_>>()
        };
        for ms in [74_000, 20_000] {
            w.desk().player.seek_ms(ms);
            w.wait().await;
            let mut seen: Vec<Vec<_>> = Vec::new();
            for part in ["open", "close", "again", "leave", "enter"] {
                match part {
                    "leave" | "enter" => w.desk().v.expanded = part == "enter",
                    _ => {
                        let mode = w.desk().v.stage.mode;
                        w.desk().show_mode(1 - mode)
                    }
                }
                for _ in 0..40 {
                    w.frames(1);
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    seen.push(words(&w))
                }
                w.wait().await;
            }
            w.desk().show_mode(0);
            w.wait().await;
            seen.retain(|v| !v.is_empty());
            assert!(seen.len() > 60 && seen.iter().all(|v| *v == seen[0]), "{full} {size:?} {ms}: {:?}", seen.iter().collect::<HashSet<_>>());
        }
    }
}
/// Menus come out of the button or the line they belong to and flow back into it, also after a choice.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn menus_grow_and_flow_back() {
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        w.go(list("m_rain")).await;
        let row = w.top("Cabin 412");
        w.at(row);
        w.wait().await;
        let dots = w.host.ctx.access_nodes().iter().find(|n| n.label == "Song options" && (n.rect.center().y - row.y).abs() < 40.).expect("three dots in the line").rect;
        w.press(dots.center());
        for n in 0..8 {
            w.frames(3);
            w.save(&format!("menu-0-{tag}-row-{n}"));
        }
        w.wait().await;
        assert_eq!(w.desk().v.menu_anchor, Some(dots), "{tag}");
        w.save(&format!("menu-1-{tag}-row"));
        let sub = w.find("Add to playlist").expect("a line with more behind it");
        w.at(sub);
        for n in 0..3 {
            w.frames(4);
            w.save(&format!("menu-2-{tag}-sub-{n}"));
        }
        w.wait().await;
        w.save(&format!("menu-3-{tag}-sub"));
        // Back over another line the submenu goes, and the menu stays.
        let next = w.find("Add to queue").expect("a line without more");
        w.at(next);
        w.wait().await;
        assert!(w.desk().v.menu.is_some() && w.desk().v.submenu.is_none(), "{tag}: only the submenu goes");
        let queued = |w: &mut Walk| w.desk().audio.upcoming.iter().filter(|u| matches!(u.source, rustify_player::UpcomingSource::UserQueue(_))).count();
        let before = queued(&mut w);
        w.click("Add to queue");
        for n in 0..4 {
            w.frames(2);
            w.save(&format!("menu-4-{tag}-chosen-{n}"));
            assert!(w.desk().menu_leaves(), "{tag}: it flows back after a choice");
        }
        // On its way out it is in nobody's way: another menu opens at once.
        w.right_press(row);
        w.frames(6);
        w.save(&format!("menu-5-{tag}-again"));
        w.wait().await;
        assert!(w.desk().v.menu.is_some() && !w.desk().menu_leaves() && w.desk().v.menu_anchor.is_none(), "{tag}: a second menu");
        assert!(w.desk().v.submenu.is_none(), "{tag}: lines that grew past the pointer open nothing");
        assert_eq!(queued(&mut w), before + 1, "{tag}: one press adds one song");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.menu.is_none() && w.desk().v.menu_exit.is_none(), "{tag}: nothing is left");
    }
}
/// The menu of the player goes back into its button bit by bit, up to the last frame.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_menu_of_the_player_flows_back() {
    use rust_glass::widgets::popup::popup_cover;
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        w.wait().await;
        w.click("More controls");
        w.wait().await;
        w.save(&format!("more-{tag}-open"));
        w.tap(Key::Escape);
        let mut covers = vec![1.];
        for n in 0..40 {
            w.save(&format!("more-{tag}-back-{n:02}"));
            covers.push(popup_cover(&mut w.host.ctx, Desk::more_id()));
            w.frames(1);
        }
        let step = covers.windows(2).map(|c| c[0] - c[1]).fold(0., f32::max);
        assert!(covers.last() == Some(&0.) && step < 0.25, "{tag}: it goes at once: {covers:?}");
        assert!(covers.windows(2).all(|c| c[1] <= c[0]), "{tag}: it comes back: {covers:?}");
        // One that is asked for on its way back does not flash.
        w.click("More controls");
        w.wait().await;
        w.tap(Key::Escape);
        w.frames(9);
        let left = popup_cover(&mut w.host.ctx, Desk::more_id());
        assert!(left > 0. && left < 1., "{tag}: {left}");
        w.click("More controls");
        for n in 0..8 {
            w.save(&format!("more-{tag}-again-{n}"));
            w.frames(1);
        }
        w.wait().await;
        assert_eq!(popup_cover(&mut w.host.ctx, Desk::more_id()), 1.);
        w.tap(Key::Escape);
        w.wait().await;
    }
}
/// The key on the player opens a menu that moves the song, or all songs, into another key.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_goes_into_another_key() {
    use crate::transpose::MusicKey;
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        w.wait().await;
        let song = w.desk().audio.now_playing.clone().expect("a song");
        let tempo = w.desk().tempo(&song.uri).cloned().expect("the bar asked for the tempo");
        let own = MusicKey::camelot(&tempo.key).expect("a key");
        let on_bar = |key: MusicKey| format!("{} {}", tr("Key"), key.place());
        let shift = |w: &mut Walk| w.desk().extra.transpose.of(&song.uri);
        w.click(&on_bar(own));
        for f in 0..6 {
            w.save(&format!("key-{tag}-open-{f}"));
            w.frames(4);
        }
        w.wait().await;
        w.save(&format!("key-{tag}-0"));
        assert!(w.node(&own.name()).is_some(), "the piano names its keys");
        // A press on the bar below it closes it, also where there is nothing, and next to the key.
        let bar = w.node(&on_bar(own)).expect("the key on the bar").rect;
        let empty = |p: &Vec2| w.host.ctx.access_nodes().iter().all(|n| !n.role.clickable() || !n.rect.expand(3.).contains(*p));
        let player = w.desk_ref().v.floating[0];
        let places = (0..400).map(|n| vec2(player.left() + (n % 100) as f32 * player.width() / 100., player.bottom() - 6. - (n / 100) as f32 * 8.));
        let below = places.filter(empty).min_by(|a, b| (a.x - bar.center().x).abs().total_cmp(&(b.x - bar.center().x).abs())).expect("an empty place");
        for at in [below, bar.min + vec2(4., 4.), bar.max - vec2(6., 6.)] {
            assert!(w.host.ctx.popup_open(Desk::key_menu_id()));
            w.press(at);
            w.wait().await;
            assert!(!w.host.ctx.popup_open(Desk::key_menu_id()), "still open after a press at {at:?}, the key is at {bar:?}");
            w.click(&on_bar(own));
            w.wait().await;
        }

        w.click(&own.moved(2).name());
        w.wait().await;
        assert_eq!(shift(&mut w), 2);
        assert!(w.node(&on_bar(own.moved(2))).is_some(), "the player shows the new key");
        w.save(&format!("key-{tag}-1"));
        w.click(tr("A semitone lower"));
        w.click(tr("A semitone lower"));
        w.click(tr("A semitone lower"));
        w.wait().await;
        assert_eq!(shift(&mut w), -1);
        assert_eq!(w.desk().extra.transpose.all, 0);
        w.click(tr("For all songs"));
        w.wait().await;
        assert_eq!((w.desk().extra.transpose.all, w.desk().extra.transpose.songs.len()), (-1, 0));
        w.save(&format!("key-{tag}-2"));
        w.click(tr("A semitone higher"));
        assert_eq!((w.desk().extra.transpose.all, shift(&mut w)), (0, 0));
        w.click(&own.moved(-5).name());
        w.click(tr("Auto"));
        w.wait().await;
        assert_eq!((shift(&mut w), w.desk().extra.transpose.songs.len()), (0, 0));
        for _ in 0..14 {
            w.click(tr("A semitone higher"));
        }
        assert_eq!(shift(&mut w), 12, "an octave is the end");
        w.wait().await;
        w.save(&format!("key-{tag}-3"));
        w.tap(Key::Escape);
        for f in 0..6 {
            w.save(&format!("key-{tag}-close-{f}"));
            w.frames(4);
        }
        w.wait().await;
        assert!(w.node(tr("For all songs")).is_none());

        // The other way in, for songs whose key nobody knows.
        w.desk().mixer.tempos.clear();
        // They may be asked for once more, for a queue that has got another length.
        w.wait().await;
        w.desk().mixer.tempos.clear();
        w.click(tr("More controls"));
        w.wait().await;
        w.click(tr("Key"));
        w.wait().await;
        w.save(&format!("key-{tag}-4"));
        let (steps, piano) = (w.node(tr("A semitone lower")).is_some(), w.node(&own.name()).is_some());
        assert!(steps && !piano, "no piano without a key: {steps} {piano}, {:?}", w.desk().mixer.tempos.len());
        w.click(tr("Auto"));
        w.tap(Key::Escape);
        w.go(Route::Settings).await;
        w.scroll_to(tr("A semitone higher"), 400.).await;
        w.save(&format!("key-{tag}-5"));
    }
}
/// No two entries of a menu look the same, apart from those that take something away.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_entry_of_a_menu_has_a_symbol_of_its_own() {
    use menus::Menu;
    let mut w = Walk::playing((1340, 1000)).await;
    w.go(list("m_road")).await;
    let page = w.app.0.pages[&list("m_road")].clone();
    let song = page.playback().expect("songs").2[1].clone();
    let Page::List(songs) = &*page else { panic!("no playlist") };
    let id = songs.uids[1].clone();
    let item = |w: &mut Walk, kind: LibraryKind| w.desk().library().iter().find(|i| i.kind == kind).cloned().expect("one in the library");
    let (record, artist) = (item(&mut w, LibraryKind::Album), item(&mut w, LibraryKind::Artist));
    let menus = [
        ("create", Menu::Create),
        ("song", Menu::Song(Box::new(song.clone()), None)),
        ("song-in-list", Menu::Song(Box::new(song.clone()), Some(("spotify:playlist:m_road".into(), id)))),
        ("song-short", Menu::Short(Box::new(song), None)),
        ("artist", Menu::Artist { uri: artist.uri.clone(), name: artist.name.clone() }),
        ("controls", Menu::Controls),
        ("person", Menu::Profile { username: "loop".into(), own: false }),
        ("list", Menu::Details("spotify:playlist:m_road".into(), "Road".into(), true)),
        ("lib-playlist", Menu::Library(item(&mut w, LibraryKind::Playlist))),
        ("lib-folder", Menu::Library(item(&mut w, LibraryKind::Folder))),
        ("lib-artist", Menu::Library(artist)),
        ("record", Menu::Record(Box::new(record))),
    ];
    for (name, menu) in menus {
        let all = w.app.0.symbols(&menu, &w.host.ctx);
        assert!(!all.is_empty(), "{name} is empty");
        assert_eq!(all.iter().any(|(i, _)| *i == Icon::ToBottom), name == "song-in-list", "{name}");
        for (n, (icon, label)) in all.iter().enumerate() {
            let twin = all[..n].iter().find(|(i, _)| i == icon && *icon != Icon::Trash);
            assert!(twin.is_none(), "{name}: {label:?} looks like {:?}", twin.unwrap().1);
        }
        {
            let tag = "sp";
            w.at(vec2(500., 120.));
            w.app.0.popup(&mut w.host.ctx, menu.clone());
            w.wait().await;
            w.save(&format!("symbols-{tag}-{name}"));
            w.desk().v.menu = None;
            w.wait().await;
        }
    }
}
/// The BPM on the player open a menu that plays the song, or all songs, at another tempo.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_plays_at_another_tempo() {
    use crate::{song_tempo::percent, transpose::MusicKey};
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        w.wait().await;
        let song = w.desk().audio.now_playing.clone().expect("a song");
        let tempo = w.desk().tempo(&song.uri).cloned().expect("the bar asked for the tempo");
        let own = tempo.bpm.round();
        let on_bar = |bpm: f32| format!("{bpm:.0} BPM");
        let key = format!("{} {}", tr("Key"), tempo.key);
        let bpm = |w: &mut Walk| (tempo.bpm * w.desk().extra.paces.of(&song.uri)).round();
        // Each of the two tells what it is for.
        for (n, (name, hint)) in [(on_bar(own), tr("Change the tempo")), (key.clone(), tr("Change the key"))].into_iter().enumerate() {
            let a = w.node(&name).unwrap_or_else(|| panic!("{name}")).rect;
            w.at(a.center());
            w.frames(70);
            w.save(&format!("bpm-{tag}-hint-{n}"));
            assert!(!hint.is_empty());
        }
        w.click(&on_bar(own));
        for f in 0..6 {
            w.save(&format!("bpm-{tag}-open-{f}"));
            w.frames(4);
        }
        w.wait().await;
        w.save(&format!("bpm-{tag}-0"));
        assert!(w.host.ctx.popup_open(Desk::tempo_menu_id()) && !w.host.ctx.popup_open(Desk::key_menu_id()));
        assert!(w.node(&MusicKey::camelot(&tempo.key).expect("a key").name()).is_none(), "no piano here");
        for _ in 0..5 {
            w.click(tr("A little faster"));
        }
        w.wait().await;
        assert_eq!(bpm(&mut w), own + 5.);
        assert!(w.node(&on_bar(own + 5.)).is_some(), "the player shows the new tempo");
        assert_eq!(w.desk().audio.speed(), w.desk().extra.paces.of(&song.uri));
        w.save(&format!("bpm-{tag}-1"));
        // The slider: its middle is the tempo of the song.
        let slider = w.host.ctx.access_nodes().iter().filter(|n| n.label == tr("Tempo")).map(|n| n.rect).next_back().expect("a slider");
        w.press(vec2(slider.left() + slider.width() * 0.75, slider.center().y));
        w.wait().await;
        w.save(&format!("bpm-{tag}-2"));
        assert!((bpm(&mut w) - tempo.bpm * 1.25).abs() < 3., "{} of {own}", bpm(&mut w));
        assert_eq!(w.desk().extra.paces.all, 1.);
        // Neither the menu nor the player moves while it is dragged, or the slider would leave the pointer.
        let still = |w: &Walk| {
            let bpm = w.host.ctx.access_nodes().iter().find(|n| n.label.ends_with(" BPM")).expect("the tempo").rect;
            let rect = |label: &str| w.node(label).unwrap_or_else(|| panic!("{label}")).rect;
            (rect(tr("Auto")), rect(&key), bpm.right())
        };
        let (places, at) = (still(&w), |k: f32| vec2(slider.left() + slider.width() * k, slider.center().y));
        w.at(at(0.75));
        w.events(&[E::PointerDown]);
        let mut before = f32::MAX;
        for n in 0..=60 {
            w.at(at(0.75 - n as f32 * 0.01));
            w.frames(2);
            assert_eq!(still(&w), places, "{tag}: step {n}");
            let now = bpm(&mut w);
            assert!(now <= before, "{tag}: from {before} to {now}");
            before = now
        }
        // The knob ends a little before the track does.
        assert!((0.58..0.66).contains(&(before / own)), "{before} of {own}");
        w.save(&format!("bpm-{tag}-2-dragged"));
        w.at(at(0.75));
        w.events(&[E::PointerUp]);
        w.wait().await;
        w.click(tr("For all songs"));
        w.wait().await;
        let pace = w.desk().extra.paces.all;
        assert!(pace > 1.2 && w.desk().extra.paces.songs.is_empty());
        w.click(tr("Auto"));
        w.wait().await;
        assert_eq!((w.desk().extra.paces.all, bpm(&mut w)), (1., own));
        w.click(tr("A little slower"));
        w.wait().await;
        assert_eq!((w.desk().extra.paces.all, bpm(&mut w), w.desk().extra.paces.songs.len()), (1., own - 1., 1));
        // The key has a menu of its own, and one closes the other.
        w.tap(Key::Escape);
        for f in 0..6 {
            w.save(&format!("bpm-{tag}-close-{f}"));
            w.frames(4);
        }
        w.wait().await;
        assert!(w.node(tr("For all songs")).is_none());
        w.click(&key);
        w.wait().await;
        w.save(&format!("bpm-{tag}-3-key"));
        assert!(w.host.ctx.popup_open(Desk::key_menu_id()) && !w.host.ctx.popup_open(Desk::tempo_menu_id()));
        // Its steps move nothing either.
        let place = |w: &Walk| (w.node(tr("Auto")).expect("the menu").rect, w.node(&on_bar(own - 1.)).expect("the tempo").rect);
        let places = place(&w);
        for n in 0..12 {
            w.click(tr("A semitone higher"));
            for _ in 0..4 {
                w.frames(1);
                assert_eq!(place(&w), places, "{tag}: semitone {n}");
            }
        }
        w.save(&format!("bpm-{tag}-3-key-moved"));
        w.click(tr("Auto"));
        w.wait().await;
        w.click(&on_bar(own - 1.));
        w.wait().await;
        w.save(&format!("bpm-{tag}-4-both"));
        assert!(!w.host.ctx.popup_open(Desk::key_menu_id()), "both are open");
        if w.host.ctx.popup_open(Desk::tempo_menu_id()) {
            w.tap(Key::Escape);
            w.wait().await;
        }

        // The other way in, for songs whose tempo nobody knows. It goes by percent.
        w.wait().await;
        w.desk().mixer.tempos.clear();
        w.click(tr("More controls"));
        w.wait().await;
        w.save(&format!("bpm-{tag}-5-more"));
        w.click(tr("Tempo"));
        w.wait().await;
        w.desk().mixer.tempos.clear();
        w.click(tr("Auto"));
        for _ in 0..3 {
            w.click(tr("A little slower"));
        }
        w.wait().await;
        w.save(&format!("bpm-{tag}-6-unknown"));
        assert_eq!(percent(w.desk().extra.paces.of(&song.uri)), "−3%");
        w.tap(Key::Escape);
        w.go(Route::Settings).await;
        w.scroll_to(tr("Tempo of all songs"), 400.).await;
        w.save(&format!("bpm-{tag}-7-settings"));
        w.click(&format!("{} (1)", tr("Reset")));
        w.wait().await;
        assert!(w.desk().extra.paces.songs.is_empty());
    }
}
/// The mark of the chosen filter runs to the next one, and nothing else in the line lights up.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_mark_runs_between_filters() {
    {
        let mut w = Walk::playing(NORMAL).await;
        w.go(Route::Search("vera".into())).await;
        for (n, name) in ["Albums", "Tracks", "Playlists", "Tracks"].iter().enumerate() {
            let a = w.node(name).expect("a filter").rect;
            w.at(a.center());
            w.frames(8);
            w.events(&[E::PointerDown]);
            w.frames(6);
            w.events(&[E::PointerUp]);
            for f in 0..8 {
                w.save(&format!("filter-{n}-{f}"));
                w.frames(2);
            }
            w.wait().await;
            w.save(&format!("filter-{n}-end"));
        }
        w.go(Route::home()).await;
        for (n, name) in ["Audiobooks", "Podcasts", "All"].iter().enumerate() {
            let p = w.host.ctx.access_nodes().iter().filter(|x| x.label == *name && x.rect.left() > 330.).map(|x| x.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).expect("a facet");
            w.at(p);
            w.frames(8);
            let old = w.host.pixels();
            w.press(p);
            // The cards leave step by step and are not gone in the frame of the click.
            let (new, wide) = (w.host.pixels(), w.size.0 as usize);
            let from = (p.y as usize + 40) * wide * 4;
            let changed = old[from..].iter().zip(&new[from..]).filter(|(a, b)| a.abs_diff(**b) > 24).count();
            assert!(changed * 100 < old.len() - from, "{name}: {changed} of {} jumped", old.len() - from);
            for f in 0..8 {
                w.save(&format!("facet-{n}-{f}"));
                w.frames(2);
            }
            w.wait().await;
            w.save(&format!("facet-{n}-end"));
        }
    }
}
/// Only what changed is drawn again, and it looks as if everything was.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn partial_frames_match_full_ones() {
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        for (n, route) in [Route::home(), list("m_rain"), Route::item("spotify:artist:juno"), Route::library(), Route::Themes].into_iter().enumerate() {
            w.go(route).await;
            for p in [vec2(420., 240.), vec2(90., 420.), vec2(700., 400.)] {
                w.at(p);
                w.frames(9);
            }
            w.host.step(&mut w.app, 0., &[]);
            let part = w.host.pixels();
            w.host.set_full_redraw(true);
            w.host.step(&mut w.app, 0., &[]);
            let full = w.host.pixels();
            w.host.set_full_redraw(false);
            let worst = part.iter().zip(&full).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            let many = part.iter().zip(&full).filter(|(a, b)| a != b).count();
            assert!(worst <= 1, "{tag}, page {n}: {many} values differ by up to {worst}");
        }
        // While music plays only the seek line and the marks of the song move.
        w.go(list("m_rain")).await;
        w.desk().player.send(PlayerCommand::SetPaused(false));
        w.wait().await;
        let mut px = 0;
        for _ in 0..60 {
            w.frames(1);
            px += w.host.info.gpu.redrawn_px;
        }
        let share = px as f32 / 60. / (w.size.0 * w.size.1) as f32;
        assert!(share < 0.3, "{tag}: {share}");
    }
}
/// The choices of a field open out of it and go back into it, as one piece all the way.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn select_fields_flow_back() {
    {
        let tag = "sp";
        let mut w = Walk::playing(NORMAL).await;
        w.go(Route::Settings).await;
        let fields = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.role == Role::ComboBox).map(|n| n.rect).collect::<Vec<_>>();
        // Below the language is the quality of the stream.
        let at = w.page().left() + 2.;
        w.at(vec2(at, 200.));
        w.events(&[E::Scroll(vec2(0., -300.))]);
        w.wait().await;
        let field = fields(&w)[1];
        w.press(field.center());
        for n in 0..10 {
            w.save(&format!("field-{tag}-open-{n}"));
            w.frames(2);
        }
        w.wait().await;
        w.save(&format!("field-{tag}-open"));
        let rows = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.role == Role::MenuItem).map(|n| n.rect.center()).collect::<Vec<_>>();
        let choice = rows(&w)[1];
        w.press(choice);
        for n in 0..14 {
            w.save(&format!("field-{tag}-shut-{n}"));
            w.frames(2);
        }
        assert!(rows(&w).is_empty(), "{tag}: nothing can be picked on the way back");
        w.wait().await;
        assert!(!w.host.ctx.wants_repaint(), "{tag}: it comes to rest");
        w.save(&format!("field-{tag}-shut"));
        // It opens again from the middle of its way back.
        w.press(field.center());
        w.wait().await;
        w.tap(Key::Escape);
        w.frames(4);
        w.press(field.center());
        w.wait().await;
        assert!(!rows(&w).is_empty(), "{tag}: a second press opens it");
        let first = rows(&w)[0];
        w.press(first);
        w.wait().await;
        w.press(field.center());
        w.wait().await;
        // A page that is left takes its menu along.
        w.go(list("m_rain")).await;
        w.go(Route::Settings).await;
        assert!(rows(&w).is_empty(), "{tag}: it does not wait on the page");
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn mix_editor_visuals() {
    let mut w = Walk::new(WIDE).await;
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
    w.desk().extra.mix_effects = false;
    w.go(list("m_road")).await;
    w.click("Mix");
    w.wait().await;
    w.save("mixui-0-list");
    let chip = w.top("Transition: Auto");
    w.press(chip);
    w.wait().await;
    w.save("mixui-1-panel");
    w.click("Expand to fullscreen");
    w.wait().await;
    w.save("mixui-2-full");
    // A dropdown opens its menu and selecting a style makes the draft custom.
    w.click("EQ");
    w.wait().await;
    w.save("mixui-2-menu");
    w.click("End bass swap");
    w.wait().await;
    let draft = w.desk().mixer.editor.as_ref().and_then(|e| e.draft).expect("a custom draft");
    assert_eq!(draft.eq, EqBlend::BassSwapAtEnd);
    w.click("Undo");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().and_then(|e| e.draft), None);
    w.click("Redo");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().unwrap().draft, Some(draft));
    w.click("Rise");
    w.wait().await;
    let draft = w.desk().mixer.editor.as_ref().and_then(|e| e.draft).expect("a preset draft");
    assert_eq!((draft.volume, draft.eq, draft.filter), (VolumeBlend::Overlap, EqBlend::BassSwap, FilterBlend::None));
    w.click("Save");
    w.wait().await;
    let stored = w.desk().extra.mixes.get("spotify:playlist:m_road").and_then(|m| m.pairs.values().next().copied());
    assert_eq!(stored.and_then(|t| t.preset), Some(rustify_core::mix::Preset::Rise));
    // No transition disables the controls and is kept when saved.
    w.click("No transition");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().and_then(|e| e.draft).and_then(|t| t.preset), Some(rustify_core::mix::Preset::NoTransition));
    w.click("Auto");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().and_then(|e| e.draft), None);
    // Try out reveals the two new effect rows and remembers the choice.
    w.click("Try out");
    w.wait().await;
    assert!(w.desk().extra.mix_effects && w.find("Effects").is_some() && w.find("Looping").is_some());
    w.click("Effects");
    w.wait().await;
    w.click("Echo ½ cut end");
    w.wait().await;
    w.click("Looping");
    w.wait().await;
    w.click("2 beat loop");
    w.wait().await;
    let custom = w.desk().mixer.editor.as_ref().unwrap().draft.unwrap();
    assert_eq!(custom.effect, rustify_core::mix::FxStyle::EchoHalfCutEnd);
    assert_eq!(custom.looping, rustify_core::mix::LoopStyle::TwoBeat);
    w.click("Wave");
    w.wait().await;
    w.click("Custom");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().unwrap().draft, Some(custom));
    w.save("mixui-3-tryout");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().mixer.editor.as_ref().is_some_and(|e| !e.expanded), "Escape leaves full screen first");
    w.tap(Key::Escape);
    w.wait().await;
    w.save("mixui-4-discard");
    w.click("Keep editing");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().unwrap().draft, Some(custom));
    w.desk().mixer.editor.as_mut().unwrap().preset_offset = 9999.;
    w.wait().await;
    w.click("No transition");
    w.wait().await;
    assert!(w.find("Play transition preview").is_none() && w.find("Stop transition preview").is_none());
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Discard");
    w.wait().await;
    assert!(w.desk().mixer.editor.is_none());
    assert_eq!(w.desk().extra.mixes["spotify:playlist:m_road"].pairs.values().next().copied(), stored);
    w.press(w.top("Transition: Rise"));
    w.wait().await;
    w.click("Auto");
    w.wait().await;
    assert!(w.desk().mixer.editor.is_some(), "a choice keeps the editor open");
    w.click("Discard");
    w.wait().await;
    assert!(w.desk().mixer.editor.is_none());
    assert_eq!(w.desk().extra.mixes["spotify:playlist:m_road"].pairs.values().next().copied(), stored);
    w.desk().extra.mix_effects = false;
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
}
/// What a frame costs while the words of a song light up in the big player and on the whole screen. Like
/// [`what_a_scroll_costs`] it prints the times.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn what_the_lyrics_cost() {
    let soft = std::env::var_os("RUST_GLASS_SOFTWARE").is_some();
    let mut w = if soft { Walk::scaled((960, 540), 0.53).await } else { Walk::scaled((1920, 1080), 1.).await };
    for name in ["Spotify"] {
        w.play("water", 1, 74_000, false).await;
        for (place, wide) in [("panel", false), ("big player", true), ("whole screen", true)] {
            w.desk().v.pane = Pane::None;
            if wide && !w.desk().v.expanded {
                w.desk().expand_player();
                w.desk().show_mode(1);
            } else if !wide {
                w.desk().v.pane = Pane::Lyrics;
            }
            w.desk().v.fullscreen = place == "whole screen";
            w.wait().await;
            w.at(vec2(3., 3.));
            w.wait().await;
            w.save(&format!("cost-{}-{}", name.replace(' ', "").to_lowercase(), place.replace(' ', "-")));
            let mut all: [Vec<f32>; 6] = Default::default();
            let mut kept = 0;
            for n in 0..if soft { 24 } else { 960 } {
                Arc::make_mut(&mut w.desk().audio).position_ms += 8;
                let start = Instant::now();
                w.host.step(&mut Still(&mut w.app), 1. / 120., &[]);
                let whole = start.elapsed().as_secs_f32() * 1000.;
                let (last, gpu) = (w.host.info.last, w.host.info.gpu);
                kept = gpu.kept.max(kept);
                if n >= 8 {
                    let row = [last.ui_ms, last.encode_ms, last.gpu_ms.unwrap_or(0.), gpu.redrawn_px as f32 / 1e6, gpu.passes as f32, whole];
                    all.iter_mut().zip(row).for_each(|(a, v)| a.push(v))
                }
            }
            // In every twentieth frame or so a line gives way to the next one, which moves them all.
            let [ui, encode, gpu, px, passes, whole] = all.map(|mut v| {
                v.sort_by(f32::total_cmp);
                let at = |percent: usize| v[(v.len() - 1) * percent / 100];
                format!("{:.2} ({:.2}, {:.2})", at(50), at(95), at(100))
            });
            println!("LYRICS {name}, {place}, {kept} shapes kept: ui {ui}, encode {encode}, gpu {gpu} ms, {px} million pixels, {passes} passes, {whole} ms in all");
        }
        w.desk().v.fullscreen = false;
        w.desk().v.expanded = false;
        w.wait().await;
    }
}
/// What a frame costs while a page is scrolled in a maximized window of a usual laptop. It only prints the
/// times, since they belong to the computer. With `RUST_GLASS_SOFTWARE=1` the processor draws, in a window of
/// half the size, which shows how much work a frame is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn what_a_scroll_costs() {
    let soft = std::env::var_os("RUST_GLASS_SOFTWARE").is_some();
    let mut w = if soft { Walk::scaled((960, 520), 0.53).await } else { Walk::scaled((1920, 1040), 1.06).await };
    w.play("water", 1, 74_000, false).await;
    for name in ["Spotify"] {
        for (route, page) in [(list("m_road"), "playlist"), (Route::home(), "home"), (Route::item("spotify:artist:juno"), "artist")] {
            w.go(route).await;
            w.wait().await;
            w.at(vec2(1000., 500.));
            w.wait().await;
            let mut all: [Vec<f32>; 7] = Default::default();
            let mut kept = 0;
            for n in 0..if soft { 32 } else { 240 } {
                // A turn of the wheel every few frames, down and up again.
                let turn = if n / (if soft { 16 } else { 60 }) % 2 == 0 { -40. } else { 40. };
                let events = if n % 4 == 0 { vec![E::Scroll(vec2(0., turn))] } else { vec![] };
                let start = Instant::now();
                w.host.step(&mut w.app, 1. / 120., &events);
                let whole = start.elapsed().as_secs_f32() * 1000.;
                let (last, gpu) = (w.host.info.last, w.host.info.gpu);
                kept = gpu.kept.max(kept);
                if n >= 8 {
                    let row = [last.ui_ms, last.encode_ms, last.gpu_ms.unwrap_or(0.), gpu.redrawn_px as f32 / 1e6, gpu.captured_px as f32 / 1e6, gpu.passes as f32, whole];
                    all.iter_mut().zip(row).for_each(|(a, v)| a.push(v))
                }
            }
            let at = |v: &mut Vec<f32>, k: f32| {
                v.sort_by(f32::total_cmp);
                v[((v.len() - 1) as f32 * k) as usize]
            };
            let [ui, encode, gpu, px, captured, passes, whole] = &mut all;
            println!(
                "SCROLL {name}, {page}, {kept} shapes kept: ui {:.2} ({:.2}), encode {:.2} ({:.2}), gpu {:.2} ({:.2}) ms, {:.2} million pixels, {:.2} behind glass, {} passes, {:.2} ms in all",
                at(ui, 0.5), at(ui, 0.95), at(encode, 0.5), at(encode, 0.95), at(gpu, 0.5), at(gpu, 0.95), at(px, 0.5), at(captured, 0.5), at(passes, 0.5), at(whole, 0.5)
            );
            assert!(kept > 0, "{name}, {page}: the picture behind the page is painted again and again");
            // The same moment, once as it is and once with nothing kept from the frames before.
            w.host.step(&mut w.app, 0., &[]);
            let quick = w.host.pixels();
            w.host.set_full_redraw(true);
            w.host.step(&mut w.app, 0., &[]);
            w.host.set_full_redraw(false);
            let off = quick.iter().zip(&w.host.pixels()).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off <= Some(1), "{name}, {page}: {off:?} off");
        }
    }
}
