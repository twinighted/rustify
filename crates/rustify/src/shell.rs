//! The window: the library on the left, the page next to it below the search, and the player
//! under all of them.
use super::*;
use rust_glass::geometry::lerp;

/// Width of the library when it is folded to covers.
pub const RAIL: f32 = 70.;
/// The narrowest library with names. How wide it gets is up to the page.
const SHELF_MIN: f32 = 280.;
/// The page next to the library keeps this, however far the edge between them is dragged.
pub const PAGE_MIN: f32 = 420.;
/// Between a panel and the page next to it, on top of the margin.
const GUTTER: f32 = 12.;
/// Narrower windows fold the library by themselves, and with the inspector open already these.
const NARROW: f32 = 940.;
const NARROW_WITH_PANE: f32 = 1100.;
pub const SLIDE: Tuning = Tuning::new(0.28, 1.);

/// How far the big player is open. It goes by the clock: other springs wait for frames that take long,
/// and there are more of these on one of the two ways, which would last longer then.
pub fn player_slide(ctx: &mut Context, open: bool) -> f32 {
    let id = Id::new("expand");
    let target = open as u8 as f32;
    let Some(mut s) = ctx.try_get::<rust_glass::animation::Spring>(id) else {
        ctx.set(id, rust_glass::animation::Spring::new(target));
        return target;
    };
    let seen = ctx.get::<f64>(id.with("at"));
    // It starts with the first frame that knows of it, however long nothing moved before.
    let elapsed = if s.velocity == 0. { (ctx.time - seen).min(1. / 60.) } else { ctx.time - seen };
    let pace = SLIDE;
    if s.step(target, ctx.tuning(pace), elapsed as f32) {
        ctx.request_repaint()
    }
    ctx.set(id, s);
    ctx.set(id.with("at"), ctx.time);
    s.value.clamp(0., 1.)
}
const ZOOM_NEEDS_ROOM: &str = "Make the window larger to zoom in further.";

/// Width of the library when its edge is dragged to `w`, with `room` for it. `None` folds it: there
/// is nothing between covers and names, so it goes to the closest.
fn shelf_at(w: f32, room: f32) -> Option<f32> {
    (w > (RAIL + SHELF_MIN) * 0.5).then(|| w.clamp(SHELF_MIN, room.max(SHELF_MIN)))
}

impl Desk {
    /// Closes the topmost thing, one per press.
    fn escape(&mut self, ctx: &mut Context) {
        if self.updater.visible() {
            let now = ctx.time;
            self.updater.dismiss(now);
            ctx.set_focus(None)
        } else if self.v.cover_view.is_some() {
            self.close_cover(ctx.time);
            ctx.set_focus(None)
        } else if self.v.credits.is_some() {
            if let Some(m) = self.v.credits.as_mut() {
                if m.closing.is_none() {
                    m.closing = Some(ctx.time);
                }
            }
            ctx.set_focus(None)
        } else if self.v.artist_modal.is_some() {
            if self.v.artist_modal.as_ref().is_some_and(|m| m.closing_at.is_none()) {
                let now = ctx.time;
                self.close_artist_modal(now);
            }
            ctx.set_focus(None)
        } else if self.dj.open {
            self.dj_escape(ctx);
        } else if ctx.close_popups() {
        } else if self.v.menu.is_none() && self.v.feed.is_some() {
            self.close_feed(ctx.time)
        } else if self.v.search_history_open || self.v.suggest_open {
            (self.v.search_history_open, self.v.suggest_open) = (false, false);
            ctx.set_focus(None)
        } else if self.stop_renaming(ctx) {
        } else if self.v.library_typing {
            self.search_library(ctx, false)
        } else if self.v.searching || !self.v.query.is_empty() && !self.v.expanded {
            self.leave_search(ctx)
        } else if self.v.editing {
            ctx.set_focus(None)
        } else if self.ab_available() && self.audio.ab_repeat != rustify_player::AbRepeat::Off {
            self.ab_action(rustify_player::AbRepeatAction::Clear);
        } else if self.v.fullscreen {
            self.v.fullscreen = false;
            if self.v.fullscreen_once {
                (self.v.player_at_once, self.v.player_rests) = (true, 0);
                self.v.expanded = false
            }
        } else if self.v.pane != Pane::None {
            self.v.pane = Pane::None
        } else if self.v.expanded {
            self.v.expanded = false
        } else if self.v.library_search {
            self.search_library(ctx, false)
        }
        self.v.editing = false
    }
    /// Clears the search, and leaves its results for the page it began on.
    fn leave_search(&mut self, ctx: &mut Context) {
        self.v.query.clear();
        self.v.search_at = None;
        self.v.searching = false;
        ctx.set_focus(None);
        if matches!(self.route, Route::Search(_)) && !self.v.past.is_empty() {
            self.history_back()
        }
    }
    fn keys(&mut self, ctx: &mut Context) {
        if !ctx.input.keys.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        // A window that became too small shows less than the chosen zoom, so a step can change nothing.
        let (at, before): (f64, f32) = ctx.get(Id::new("zoomed"));
        if ctx.time > at && before > 0. {
            ctx.set(Id::new("zoomed"), (0f64, 0f32));
            if before == ctx.pixels_per_point {
                ctx.toast(Some(Icon::Info), tr(ZOOM_NEEDS_ROOM))
            }
        }
        if self.editing_mix() || self.mixer.confirm.is_some() {
            self.mix_keys(ctx);
            return;
        }
        if ctx.input.take_key(Key::Escape) {
            self.escape(ctx);
            return;
        }
        if self.updater.visible()
            || self.dj.editing
            || self.v.artist_modal.is_some()
            || self.v.credits.is_some()
            || self.v.cover_view.is_some()
            || self.v.feed.is_some()
        {
            return;
        }
        // The two buttons on the side of a mouse.
        if !self.v.editing && ctx.input.take_back() {
            ctx.close_popups();
            self.history_back()
        }
        if !self.v.editing && ctx.input.take_forward() {
            ctx.close_popups();
            self.history_forward()
        }
        self.shortcuts(ctx)
    }
    /// Ends the motion of a pane that was closed at once.
    pub fn drop_pane(&mut self, ctx: &mut Context) {
        if std::mem::take(&mut self.v.pane_at_once) && self.v.pane == Pane::None {
            ctx.set(Id::new("inspector"), rust_glass::animation::Spring::new(0.))
        }
    }
    /// Makes the interface a step larger or smaller, or with 0 as large as usual.
    pub fn rescale(&mut self, ctx: &mut Context, by: i8) {
        let now = self.extra.zoom.clamp(-ZOOM_STEPS, ZOOM_STEPS);
        let next = if by == 0 { 0 } else { (now + by).clamp(-ZOOM_STEPS, ZOOM_STEPS) };
        let room = ctx.screen.size() * (zoom(now) / zoom(next));
        // A tiled window can be smaller than the smallest one. The usual size and less still fit it.
        if by > 0 && next > 0 && (room.x < MIN_SIZE.0 || room.y < MIN_SIZE.1) {
            ctx.toast(Some(Icon::Info), tr(ZOOM_NEEDS_ROOM));
        } else if next != now {
            ctx.set(Id::new("zoomed"), (ctx.time, if next > 0 { ctx.pixels_per_point } else { 0. }));
            self.extra.zoom = next;
            self.save();
            ctx.request_repaint()
        }
    }
    /// Starts a frame: shortcuts and the release notes. Returns whether the notes are up.
    fn begin(&mut self, ctx: &mut Context) -> bool {
        self.v.right_targets.clear();
        self.v.library_drop_over = false;
        let show_news = self.news.as_ref().is_some_and(|news| {
            news.visible()
                || (matches!(self.route, Route::Home(_))
                    && self.pages.contains_key(&self.route)
                    && !self.v.expanded
                    && !self.v.editing
                    && !self.dj.open
                    && self.v.menu.is_none()
                    && !self.updater.visible()
                    && !ctx.any_active())
        });
        if show_news {
            ctx.set_focus(None);
        } else if let Some(action) = self.v.recording {
            self.record_shortcut(ctx, action)
        } else if self.v.menu.is_none() || self.menu_leaves() {
            self.keys(ctx);
        }
        self.v.editing = false;
        show_news
    }
    /// The look of the version, and what the listener's own style changes about it. The first part
    /// takes back what a style no longer says, so the two belong together.
    pub fn apply_look(&mut self, ctx: &mut Context) {
        let from = Some(css::active().sizes());
        if self.v.look_from != from {
            // The first one is there already.
            if self.v.look_from.is_some() {
                self.look = Look::of(Skin::Spotify)
            }
            self.v.look_from = from
        }
        self.look.apply(ctx);
        css::apply_to_context(ctx, ACCENT);
    }
    pub fn shell(&mut self, ctx: &mut Context, _g: ImageId) {
        #[cfg(feature = "lab")]
        self.lab_keys(ctx);
        let show_news = self.begin(ctx);
        self.apply_look(ctx);
        let all = ctx.screen;
        ctx.background().fill(all, 0., css::active().bg_top.unwrap_or(Color::BLACK));
        self.spotify_layout(ctx);
        self.overlays(ctx, show_news);
        #[cfg(feature = "lab")]
        self.tuner(ctx);
    }
    /// Folds the library where the window has no room for it. `most` is what it may take while no
    /// side panel is open, and `side` what an open one takes away from that. Returns its edge,
    /// unless that is stuck, and the room there is for it.
    pub fn fit_library(&mut self, ctx: &mut Context, most: f32, side: Option<f32>) -> (Option<Response>, f32) {
        let (room, side_open) = (most - side.unwrap_or(0.), side.is_some());
        // Zoom leaves the smallest window a hair short of its size.
        let fits = room > SHELF_MIN - 0.5;
        self.v.library_stuck = most <= SHELF_MIN - 0.5;
        // What is opened by hand in a narrow window folds again with the next wide one.
        self.v.library_narrow = ctx.screen.width() < if side_open { NARROW_WITH_PANE } else { NARROW };
        self.v.library_open &= self.v.library_narrow;
        let edge = (fits && !self.v.fullscreen).then(|| self.pull_library(ctx, room));
        self.v.rail = !fits || if self.v.library_narrow { !self.v.library_open } else { self.extra.compact };
        (edge, room)
    }
    /// Width of the library when it is open.
    pub fn library_width(&self, room: f32) -> f32 {
        let w = if self.extra.library_width > 0. { self.extra.library_width } else { self.look.side };
        w.clamp(SHELF_MIN, room.max(SHELF_MIN))
    }
    /// Resizes the library while its edge is held, or with the arrow keys. A press without a drag
    /// folds it to covers and opens it again. The Spotify version has a button for the first.
    fn pull_library(&mut self, ctx: &mut Context, room: f32) -> Response {
        let id = Id::new("library-edge");
        let layer = ctx.layer(id, Order::Bar);
        let r = ctx.interact(id, self.v.library_edge, Rect::EVERYTHING, layer, Sense::Drag);
        let (folded, open) = (self.v.rail, self.library_width(room));
        let now = if folded { RAIL } else { open };
        // Opening it is not a wish for the width it happens to have in this window.
        let (mut fold, mut unfold, edge_folds) = (false, false, false);
        let mut to = ctx.take_access_number(id).map(|w| w as f32);
        if r.pressed {
            self.v.library_pull = now;
            self.v.library_grabbed = now
        } else if r.held && r.delta.x != 0. {
            self.v.library_pull += r.delta.x;
            to = Some(self.v.library_pull)
        } else if r.released && folded {
            unfold = (self.v.library_pull - RAIL).abs() < 4.
        } else if r.released && (self.v.library_pull - self.v.library_grabbed).abs() < 2. {
            fold = edge_folds
        }
        if r.focused && folded && (ctx.input.take_key(Key::Right) || ctx.input.take_key(Key::Enter)) {
            unfold = true
        } else if r.focused && edge_folds && ctx.input.take_key(Key::Enter) {
            fold = true
        } else if r.focused && !folded {
            if ctx.input.take_key(Key::Right) {
                to = Some(now + 20.)
            } else if ctx.input.take_key(Key::Left) {
                // A step below the narrowest is as far as the covers.
                to = Some(if now > SHELF_MIN { (now - 20.).max(SHELF_MIN) } else { RAIL })
            }
        }
        if let Some(w) = to {
            let w = shelf_at(w.round(), room);
            self.fold_library(w.is_none());
            self.extra.library_width = w.unwrap_or(self.extra.library_width)
        } else if fold || unfold {
            self.fold_library(fold)
        }
        if r.released || to.is_some() && !r.held {
            self.save()
        }
        if r.hovered || r.held {
            ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal
        }
        r
    }
    /// The gap between the library and the page. It shows a line while it can be dragged.
    pub fn library_edge(&mut self, ctx: &mut Context, shelf: Rect, r: Option<Response>, room: f32) {
        let gap = self.look.gap;
        let a = rect(shelf.right() - 4., shelf.top(), gap + 4., shelf.height());
        self.v.library_edge = if r.is_some() { a } else { Rect::default() };
        let Some(r) = r else { return };
        let layer = ctx.layer(r.id, Order::Bar);
        let mut ui = Ui::new(ctx, layer, r.id, a);
        let t = ui.ctx.animate_bool(r.id.with("hover"), r.hovered || r.held, Tuning::SNAP);
        let (rest, faint) = (1., 0.);
        let tall = a.height() - 2. * self.look.radius;
        let line = Rect::from_center_size(vec2(shelf.right() + gap * 0.5, a.center().y), vec2(3., lerp(44f32.min(tall), tall, rest)));
        ui.painter().fill(line, Corner::Capsule, Color::white(lerp(faint, 0.32, t)));
        ui.focus_ring(r.id, line, 5.);
        if let Some(p) = r.pointer.filter(|_| r.hovered && !r.held && self.v.rail) {
            let label = if self.v.rail { tr("Open library") } else { tr("Show covers only") };
            beside(&mut ui, r.id, Rect::from_center_size(vec2(line.right(), p.y), Vec2::ZERO), label)
        }
        if let Some(n) = ui.access(r.id, rust_glass::accessibility::Role::Slider, a) {
            n.label(tr("Library width")).numeric(shelf.width().into(), RAIL.into(), room.into(), None);
        }
        ui.focusable(r.id)
    }
    /// Menus, dialogs and the DJ, above whatever the layout has drawn.
    fn overlays(&mut self, ctx: &mut Context, show_news: bool) {
        let light = ctx.set_negative(false);
        self.dj_panel(ctx);
        ctx.set_negative(light);
        // Its menus open above it.
        self.feed_window(ctx);
        self.menu(ctx);
        self.cover_view(ctx);
        self.credits_modal(ctx);
        self.artist_modal(ctx);
        self.mix_dialog(ctx);
        if show_news {
            if self.news.as_mut().is_some_and(|news| news.show(ctx)) {
                self.news = None;
                ctx.request_repaint();
            }
        } else {
            self.updater.show(ctx, self.extra.reduce);
        }
        self.dj_dismiss(ctx);
        self.drag_preview(ctx);
    }
    /// The page of the current route with its transitions. `insets` keep room for bars that
    /// float over `body`, `fade` dissolves the edges.
    pub fn content(
        &mut self,
        ctx: &mut Context,
        body: Rect,
        chrome: f32,
        insets: (f32, f32),
        old_insets: (f32, f32),
        fade: (f32, f32),
        lang_alpha: f32,
        lang_slide: f32,
    ) {
        // Everything on the page moves by whole pixels, or each part of it would round its own way
        // and tremble against the others.
        let ppp = ctx.pixels_per_point;
        let whole = |v: f32| (v * ppp).round() / ppp;
        let body = body.snap(ppp);
        let p = self.pages.get(&self.route).cloned();
        if let Some(m) = self.v.cover_morph.clone() {
            let ready = p.is_some();
            let x = if m.at >= 0. {
                ((ctx.time - m.at).max(0.) / motion::secs(Move::Page, MORPH_DURATION)).clamp(0., 1.) as f32
            } else {
                0.
            };
            let fade = if ready {
                if self.v.page_in_at > 0. {
                    ((ctx.time - self.v.page_in_at) / motion::secs(Move::Page, MORPH_DURATION)).clamp(0., 1.) as f32
                } else {
                    x
                }
            } else {
                0.
            };
            if m.at >= 0. && x >= 1. && ready && fade >= 1. {
                self.v.cover_morph = None;
            }
        }
        let transition = self.v.transition;
        let reveal = matches!(transition, Transition::Reveal);
        let waits = p.is_none() && self.loading.contains_key(&self.route);
        if reveal && self.v.entered < 0. {
            self.v.entered = ctx.time;
        }
        let t = if ctx.theme.reduce_motion || !reveal {
            0.
        } else if self.v.entered < 0. {
            1.
        } else {
            (1. - ((ctx.time - self.v.entered) as f32 / motion::secs(Move::Page, PAGE_FADE) as f32).clamp(0., 1.)).powi(3)
        };
        let slide = match transition {
            Transition::Slide(_) | Transition::SlideX(_) | Transition::Morph | Transition::Unfold
                if !ctx.theme.reduce_motion =>
            {
                if self.v.transition_at < 0. {
                    self.v.transition_at = ctx.time;
                }
                let morph = matches!(transition, Transition::Morph);
                let sign = match transition {
                    Transition::Slide(s) | Transition::SlideX(s) => s,
                    _ => 0.,
                };
                let long = match transition {
                    Transition::Morph => MORPH_DURATION,
                    Transition::Unfold => UNFOLD,
                    _ => 0.24,
                };
                let x = ((ctx.time - self.v.transition_at).max(0.) as f32 / motion::secs(Move::Page, long) as f32).clamp(0., 1.);
                let ease_out = |v: f32| {
                    let v = v.clamp(0., 1.);
                    1. - (1. - v).powi(3)
                };
                let smooth = |v: f32| {
                    let v = v.clamp(0., 1.);
                    v * v * (3. - 2. * v)
                };
                let (out, inn) = if morph {
                    (smooth(x / 0.72), ease_out(x))
                } else if transition == Transition::Unfold {
                    (smooth(x / 0.4), x)
                } else {
                    (ease_out(x / 0.26), ease_out((x - 0.20) / 0.80))
                };
                if x < 1. {
                    ctx.request_repaint();
                }
                Some((
                    if morph { 0. } else { sign },
                    out,
                    inn,
                    !morph && matches!(transition, Transition::SlideX(_)),
                ))
            }
            _ => None,
        };
        let (mut new_dx, mut new_dy, old_dx, old_dy, mut slide_a, mut old_a) = match slide {
            Some((sign, out, inn, true)) => (
                sign * 16. * (1. - inn),
                0.,
                -sign * 8. * out,
                0.,
                inn,
                1. - out,
            ),
            Some((sign, out, inn, false)) => (
                0.,
                sign * 12. * (1. - inn),
                0.,
                -sign * 8. * out,
                inn,
                1. - out,
            ),
            None => (0., 0., 0., 0., 1., 0.),
        };
        // A page that opens from a card comes in from the side, under the flying cover.
        if matches!(transition, Transition::Morph) && slide.is_some() {
            new_dx = 19. * (1. - slide_a);
            new_dy = 0.;
        }
        // The page with all covers of a shelf draws them on their way, so it stays in sight.
        if slide.is_none_or(|s| s.2 >= 1.) {
            self.v.flight = None
        }
        let landing = self.v.flight.as_ref().is_some_and(|f| f.back);
        if let (Some(_), Some((_, out, ..))) = (&self.v.flight, slide) {
            (slide_a, old_a) = if landing { (out, 1.) } else { (1., 1. - out) }
        }
        // One that had to load comes in when it is there, though the way to it is over.
        let page_in = if slide.is_some() && self.v.page_in_at > 0. {
            let long = if matches!(transition, Transition::Morph) { MORPH_DURATION } else { PAGE_FADE };
            let v = ((ctx.time - self.v.page_in_at) / motion::secs(Move::Page, long)).clamp(0., 1.) as f32;
            if v < 1. {
                ctx.request_repaint();
            }
            1. - (1. - v).powi(3)
        } else {
            1.
        };
        if t > 0. {
            ctx.request_repaint()
        }
        if chrome <= 0.001 {
            return;
        }
        let hero = Self::hero_slot(body, insets.0);
        let hero = Rect::from_min_size(hero.snap(ppp).min, hero.size());
        let (old_by, new_by) = (vec2(whole(old_dx), whole(old_dy)), vec2(whole(new_dx), whole(new_dy + lang_slide)));
        let mut page_scroll = 0.;
        // Between the library and the page a cover flies over the glass, not under it.
        let over = self.v.cover_morph.as_ref().is_some_and(|m| [m.from, m.to].iter().any(|r| r.width() > 1. && r.left() < body.left() - GUTTER));
        region(ctx, "content", body, |ui| {
            let clip = if matches!(&self.route, Route::Search(q) if !q.is_empty()) {
                // Only the results of a search leave a margin on the page.
                body.expand2(vec2(spotify::SIDE, 0.))
            } else {
                body
            };
            ui.clip = clip;
            if slide.is_some_and(|s| s.2 >= 1.) {
                self.v.prev_page = None;
                self.v.prev_route = None;
            }
            let old = (body.translate(old_by), ((1. - t) * chrome * old_a).clamp(0., 1.));
            if slide.is_some() && !landing {
                self.old_page(ui, old, old_insets, fade);
            }
            ui.opacity = (1. - t) * chrome * slide_a * page_in * lang_alpha;
            let route = self.route.clone();
            page_scroll = self.page_view(
                ui,
                &route,
                p.as_deref(),
                body.translate(new_by),
                insets,
                fade,
            );
            self.v.page_scroll = page_scroll;
            if landing {
                self.old_page(ui, old, old_insets, fade)
            }
            ui.opacity = 1.;
            if !over {
                self.draw_cover_morph(ui, Some(body), hero, p.is_some(), page_scroll, new_by)
            }
            if !self.v.fullscreen {
                chrome::cover_title_bar(ui, chrome::top_inset(0.))
            }
        });
        if over {
            let id = Id::new("flying-cover");
            let (layer, all) = (ctx.layer(id, Order::Window), ctx.screen);
            self.draw_cover_morph(&mut Ui::new(ctx, layer, id, all), None, hero, p.is_some(), page_scroll, new_by)
        }
        let spinner_alpha = if let Some(done) = self.v.loading_done {
            let v = ((ctx.time - done) / SPINNER_FADE).clamp(0., 1.) as f32;
            if v >= 1. {
                self.v.loading_done = None;
                self.v.loading_out_from = 0.;
                0.
            } else {
                ctx.request_repaint();
                self.v.loading_out_from * (1. - v * v * (3. - 2. * v))
            }
        } else if p.is_none() {
            if let Some(since) = self.v.loading_since {
                let v = ((ctx.time - since) / SPINNER_FADE).clamp(0., 1.) as f32;
                if v < 1. {
                    ctx.request_repaint();
                }
                1. - (1. - v).powi(3)
            } else {
                0.
            }
        } else {
            0.
        };
        if spinner_alpha > 0.002 && !ctx.theme.reduce_motion {
            region(ctx, "loading", body, |ui| {
                spinner(ui, body.center(), spinner_alpha)
            });
        }
    }
    /// The page that is left, while it goes.
    fn old_page(&mut self, ui: &mut Ui, (body, opacity): (Rect, f32), insets: (f32, f32), fade: (f32, f32)) {
        let Some(route) = self.v.prev_route.clone().filter(|_| opacity > 0.001) else { return };
        let page = self.v.prev_page.clone();
        if page.is_none() && !route.is_local() {
            return;
        }
        let bright = self.v.flight.as_ref().is_some_and(|f| f.back);
        ui.add_enabled(bright, |ui| {
            ui.opacity = opacity / if bright { 1. } else { OFF };
            self.v.rendering_old = true;
            self.page_view(ui, &route, page.as_deref(), body, insets, fade);
            self.v.rendering_old = false;
        });
    }
    /// The search field: debounced, opens pasted links, Enter keeps the query.
    pub fn search_box(&mut self, ui: &mut Ui, w: f32, hint: &str) {
        let submit = ui.ctx.input.key(Key::Enter) && !self.dj.editing && self.v.menu.is_none();
        // The icon and the margins of the field take 50 points.
        // The field makes a long one a little smaller before it has to be cut.
        let short = fitted(ui, hint, &TextStyle::new(ui.ctx.theme.body_size * 0.84), w - 50.);
        let hint = short.as_ref().map_or(hint, |t| t.as_str());
        let submit = !self.pick_suggestion(ui.ctx) && submit;
        let field = TextEdit::new(&mut self.v.query).search().hint(hint).width(w);
        let r = ui.add(field);
        ui.ctx.access_label(r.id, tr("Search"));
        (self.v.search_rect, self.v.search_id) = (r.rect, Some(r.id));
        let sent = std::mem::take(&mut self.v.focus_search);
        if sent {
            ui.ctx.set_focus(Some(r.id));
            ui.ctx.request_repaint()
        }
        // Enter takes the focus from the field, so look at the frame before as well.
        let had = std::mem::replace(&mut self.v.searching, r.focused);
        self.v.editing |= r.focused;
        if r.focused && !had {
            // The keys can bring one here while the DJ is open, which would lie above the results.
            self.dj_close()
        }
        // Where the field got the keyboard with its page, the list of what was searched would only
        // cover that page. It comes with a click.
        let asked = r.focused && !had;
        if asked && self.v.query.trim().is_empty() {
            self.v.search_history_open = true;
            self.refresh_history(ui.ctx.time, false)
        }
        let typed = self.v.query.trim().to_owned();
        if r.changed {
            self.v.search_history_open = false;
            self.v.suggest_pick = None;
            self.v.suggest_open = false;
            self.v.search_at = Some(ui.ctx.time + 0.31)
        }
        if let Some(at) = self.v.suggest_at {
            if ui.ctx.time >= at {
                self.v.suggest_at = None;
                self.jobs.suggest(typed)
            } else {
                ui.ctx.request_repaint_after(Duration::from_secs_f64(at - ui.ctx.time))
            }
        }
        // Enter takes the keyboard from the field before this sees it. Tab has taken it to the recent
        // searches, where Enter opens one.
        let submit = submit && (r.focused || had && ui.ctx.key_focus().is_none());
        if !submit && self.v.search_at.is_none_or(|at| ui.ctx.time < at) {
            return;
        }
        self.v.search_at = None;
        self.v.search_history_open = false;
        self.v.suggest_open = false;
        self.v.suggest_at = None;
        let q = self.v.query.trim().to_owned();
        if let Some(route) = Route::link(&q) {
            ui.ctx.set_focus(None);
            self.go(route)
        } else if matches!(self.route, Route::Search(_)) {
            // Typing on refines the page in place, so Back leaves the search in one step.
            self.route = Route::Search(q.clone());
            self.v.transition = Transition::Reveal;
            self.v.transition_at = -1.;
            self.v.entered = -1.;
            let r = self.route.clone();
            self.ensure(&r)
        } else if !q.is_empty() {
            self.go(Route::Search(q.clone()))
        }
        if submit {
            self.extra.remember(&q);
            ui.ctx.set_focus(None)
        }
    }
    /// Moves through what is offered with the arrow keys. Enter opens the line they went to, which this
    /// returns.
    fn pick_suggestion(&mut self, ctx: &mut Context) -> bool {
        if !self.v.suggest_open || !self.v.searching {
            return false;
        }
        let (words, items) = (self.v.suggestions.words.len(), self.v.suggestions.items.len());
        let all = words + items;
        if ctx.input.take_key(Key::Down) && all > 0 {
            self.v.suggest_pick = Some(self.v.suggest_pick.map_or(0, |n| (n + 1).min(all - 1)))
        }
        if ctx.input.take_key(Key::Up) {
            self.v.suggest_pick = self.v.suggest_pick.and_then(|n| n.checked_sub(1))
        }
        let Some(n) = self.v.suggest_pick.filter(|n| *n < all && ctx.input.key(Key::Enter)) else {
            return false;
        };
        if n < words {
            // The field searches for that word then.
            self.v.query = self.v.suggestions.words[n].clone();
            return false;
        }
        let item = self.v.suggestions.items[n - words].0.clone();
        self.open_found(ctx, item, None);
        true
    }
    /// Opens something from the lists below the search field.
    fn open_found(&mut self, ctx: &mut Context, item: RecentItem, from: Option<Rect>) {
        ctx.set_focus(None);
        self.v.suggest_open = false;
        self.v.search_history_open = false;
        self.remember_history(item.clone());
        let Some(route) = Route::link(&item.uri) else {
            return self.go(Route::Search(item.title));
        };
        let round = item.kind == EntityKind::Artist;
        if !from.is_some_and(|from| self.morph_open_overlay(route.clone(), item.art, round, Icon::Music, from)) {
            self.go(route)
        }
    }
    /// What was opened from the search before, below its field while that is empty.
    pub fn recent_searches(&mut self, ctx: &mut Context) {
        const LINE: f32 = 52.;
        let t = ctx.animate_bool(Id::new("recent-searches"), self.v.search_history_open, motion::tune(Move::Menus, Tuning::SNAP));
        if t <= 0.001 && !self.v.search_history_open {
            return;
        }
        let field = self.v.search_rect;
        let items = self.history_items();
        let w = field.width().clamp(380., 560.);
        let top = field.bottom() + 12.;
        let tall = 32. + items.len().max(1) as f32 * LINE + 44. + 24.;
        let x = (field.left() - 12.).clamp(self.look.gap, (ctx.screen.right() - w - self.look.gap).max(self.look.gap));
        // It ends above the player and leaves some of the page in sight. The rest scrolls.
        let (all, bar) = (ctx.screen, self.v.floating[0]);
        let below = if bar.width() > 1. { bar.top().min(all.bottom()) } else { all.bottom() };
        let most = (all.height() * 0.6).max(100. + 3. * LINE).min(below - top - self.look.gap);
        let panel = rect(x, top, w, tall.min(most));
        let open = self.v.search_history_open;
        let mark = ctx.focus_mark();
        let mut rows: Vec<Id> = Vec::new();
        let loading = self.v.history_loading;
        let (mut gone, mut clear, mut browse) = (None, false, false);
        let mut opened: Option<(RecentItem, Rect)> = None;
        Panel::new("recent-searches", panel).material(ctx.theme.thick.over_text()).presence(t).order(Order::Window).padding(12.).corner(self.look.radius).show(ctx, |ui| {
            ui.opacity *= t;
            ui.enabled = open;
            ui.spacing = 0.;
            let a = row(ui, 32.);
            text(ui, sub(a, 8., 0., a.width() - 16., 28.), tr("Recent searches"), 14., Weight::Semibold, MUTED);
            if items.is_empty() {
                let a = row(ui, LINE);
                let l = clamp(ui, if loading { tr("Loading…") } else { tr("What you open from the search shows up here") }, 14., Weight::Regular, a.width() - 16., 2);
                ui.painter().text(a.min + vec2(8., 5.), &l, MUTED)
            } else {
                let h = ui.available_height() - 44.;
                ScrollArea::new().id("recent").height(h).fade(4., 14.).show_rows(ui, LINE, items.len(), |ui, range| {
                    for i in range {
                        let item = &items[i];
                        let b = row(ui, LINE);
                        let title = item_title(&item.uri, &item.title);
                        let (r, _) = hit(ui, ("recent", &item.uri), b, title);
                        rows.push(r.id);
                        let forget = ui.make_id(("forget", &item.uri));
                        let inside = ui.ctx.input.pointer.is_some_and(|p| b.contains(p) && ui.clip.contains(p))
                            || ui.ctx.shows_focus(r.id)
                            || ui.ctx.shows_focus(forget);
                        let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP);
                        ui.painter().fill(b, 12., Color::white(0.08 * h));
                        let person = item.uri.starts_with("spotify:user:");
                        let round = item.kind == EntityKind::Artist || person || item.uri.starts_with("spotify:author:");
                        let art = sub(b, 6., 6., 40., 40.);
                        self.cover(ui, art, &item.art, round, if person { Icon::User } else { Icon::Music });
                        text(ui, sub(b, 58., 6., b.width() - 104., 22.), title, 14.5, Weight::Semibold, WHITE);
                        text(ui, sub(b, 58., 28., b.width() - 104., 18.), &i18n::subtitle(&item.subtitle), 12.5, Weight::Regular, MUTED);
                        let old = ui.opacity;
                        ui.opacity *= h;
                        if icon(ui, ("forget", &item.uri), sub(b, b.width() - 42., 9., 34., 34.), Icon::Close, tr("Remove from recent searches"), false) {
                            gone = Some(item.uri.clone())
                        } else if r.clicked() {
                            opened = Some((item.clone(), art))
                        }
                        ui.opacity = old;
                    }
                })
            }
            let a = sub(ui.available(), 0., 8., ui.available_width(), 32.);
            let w = button_width(ui, tr("Browse categories"), 13., 28., 142.);
            let clear_w = button_width(ui, tr("Clear"), 13., 28., 64.);
            browse = chip(ui, "browse", sub(a, 6., 0., w, 32.), tr("Browse categories"), 13., false);
            clear = !items.is_empty() && chip(ui, "clear", sub(a, w + 14., 0., clear_w, 32.), tr("Clear"), 13., false)
        });
        if let Some(id) = self.v.search_id.filter(|_| open) {
            // Tab and the arrows go on from the field to what it has opened.
            let inside = ctx.focus_after(mark, id);
            let i = &ctx.input;
            let outside = i.pressed && i.pointer.is_some_and(|p| !panel.contains(p) && !field.contains(p));
            let left = !self.v.searching && !inside && !i.down && !i.pressed && !i.released;
            if outside || left || !i.focused || self.v.fullscreen {
                self.v.search_history_open = false;
                ctx.request_repaint()
            }
            let step = ctx.input.take_key(Key::Down) as i32 - ctx.input.take_key(Key::Up) as i32;
            // The field comes before the first one.
            let at = rows.iter().position(|r| ctx.shows_focus(*r)).map(|i| i as i32);
            let next = at.or(self.v.searching.then_some(-1)).map(|at| at + step).filter(|_| step != 0);
            match next {
                Some(-1) => ctx.focus_with_keys(id),
                Some(n) => {
                    if let Some(row) = usize::try_from(n).ok().and_then(|n| rows.get(n)) {
                        ctx.focus_with_keys(*row)
                    }
                }
                None => {}
            }
            // The button that was pressed goes away.
            if inside && (gone.is_some() || clear) {
                ctx.focus_with_keys(id)
            }
        }
        if let Some(uri) = gone {
            self.remove_history_item(&uri)
        }
        if clear {
            self.clear_history()
        }
        if browse {
            ctx.set_focus(None);
            self.go(Route::Search(String::new()))
        }
        if let Some((item, from)) = opened {
            ctx.set_focus(None);
            match Route::link(&item.uri) {
                Some(route) => {
                    let round = item.kind == EntityKind::Artist;
                    if !self.morph_open_overlay(route.clone(), item.art, round, Icon::Music, from) {
                        self.go(route)
                    }
                }
                None => self.go(Route::Search(item.title)),
            }
        }
    }
    pub fn history_buttons(&mut self, ui: &mut Ui, a: Rect) {
        let w = a.width() * 0.5;
        for (i, ic, label, on) in [(0., Icon::ChevronLeft, "Back", !self.v.past.is_empty()), (1., Icon::ChevronRight, "Forward", !self.v.forward.is_empty())] {
            let b = sub(a, i * w, 0., w, a.height());
            if !on {
                ui.painter().icon(b.center(), 19., ic, Color::white(0.26))
            } else if icon(ui, label, b, ic, tr(label), false) {
                if i == 0. { self.history_back() } else { self.history_forward() }
            }
        }
    }
    /// The listener's picture, which opens the settings.
    pub fn me(&mut self, ui: &mut Ui, a: Rect) {
        let (r, h) = hit(ui, "me", a, tr("Profile and settings"));
        let art = match self.pages.get(&Route::Profile).map(AsRef::as_ref) {
            Some(Page::Profile(p)) => p.avatar.clone(),
            _ => ImageSet::default(),
        };
        self.cover(ui, a, &art, true, Icon::User);
        let on = self.route == Route::Settings;
        ui.painter().stroke(a.expand(2.), Corner::Capsule, 1.5, Color::white(h * 0.8).lerp(accent_color(), on as u8 as f32));
        if r.hovered {
            tooltip(ui.ctx, r.id, a, tr("Profile and settings"))
        }
        if r.clicked() {
            if self.route != Route::Settings {
                self.v.next_transition = Some(Transition::SlideX(1.0));
            }
            self.go(Route::Settings)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_big_player_closes_as_fast_as_it_opens() {
        // Quick frames on the way up, and slow ones on the way down.
        let mut ctx = Context::new();
        player_slide(&mut ctx, false);
        let mut way = |open: bool, frame: f64| {
            ctx.time += 5.;
            let mut at = Vec::new();
            for _ in 0..(0.6 / frame) as usize {
                let x = player_slide(&mut ctx, open);
                at.push(if open { x } else { 1. - x });
                ctx.time += frame;
            }
            at
        };
        let (up, down) = (way(true, 1. / 120.), way(false, 1. / 10.));
        for (n, x) in down.iter().enumerate() {
            assert!((x - up[n * 12]).abs() < 0.03, "after {n} tenths: {x} and {}", up[n * 12])
        }
        assert!(up[12] > 0.4 && *up.last().unwrap() > 0.999);
    }
    #[test]
    fn the_library_stops_at_its_limits_and_folds_below_them() {
        assert_eq!(shelf_at(350., 900.), Some(350.));
        assert_eq!(shelf_at(2000., 900.), Some(900.), "never up to the right side of the window");
        assert_eq!(shelf_at(2000., 279.9), Some(SHELF_MIN), "the smallest window has room for the narrowest one");
        assert_eq!(shelf_at(200., 900.), Some(SHELF_MIN));
        assert_eq!(shelf_at(150., 900.), None);
        assert_eq!(shelf_at(-40., 900.), None);
    }
}
