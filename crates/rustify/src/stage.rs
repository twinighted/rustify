//! The big player, and what the inspector says about the song.
use super::*;
use menus::Menu;
use rust_glass::geometry::lerp;
use std::sync::atomic::Ordering;
/// Height of the title and controls next to the big cover.
const DECK: f32 = 256.;
#[derive(Default)]
pub struct Stage {
    /// Direction the listener skipped in, until the next track arrives.
    requested: i8,
}
/// The big player below its first line, the room between its columns, and whether there is only one.
fn columns(a: Rect) -> (Rect, f32, bool) {
    let b = Rect { min: a.min + vec2(0., 52.), max: a.max - vec2(0., 12.) };
    (b, if b.width() < 760. { 28. } else { 48. }, b.width() < 560.)
}
pub(crate) fn phase(time: f64, start: f64, duration: f64) -> f32 {
    let x = ((time - start) / duration).clamp(0., 1.) as f32;
    1. - (1. - x).powi(3) * (1. + 3. * x)
}
impl Desk {
    pub fn skip(&mut self, step: i8) {
        self.v.stage.requested = step;
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.v.remote_ab.clear();
            self.connect.skip(&id, step);
        } else if step < 0 {
            self.player.previous()
        } else {
            self.player.next()
        }
    }
    pub fn track_transition(&mut self, ctx: &Context, next: &PlayerState) {
        if let Some(media) = &self.media {
            let step = media.direction.swap(0, Ordering::Relaxed);
            if step != 0 {
                self.v.stage.requested = step
            }
        }
        if self.audio.now_playing.as_ref().map(|t| &t.uri)
            != next.now_playing.as_ref().map(|t| &t.uri)
        {
            let sign = if self.v.stage.requested < 0 { -1. } else { 1. };
            self.v.stage.requested = 0;
            self.v.bar_old = self.audio.now_playing.clone();
            self.v.bar_old_format = self.audio.format_label.clone();
            self.v.bar_sign = sign;
            self.v.bar_since = ctx.time;
            self.v.seek = None
        } else if self.audio.position_ms > 2000 && next.position_ms < 500 {
            self.v.stage.requested = 0
        }
    }
    /// The big player: cover with its title and controls right beside it.
    pub fn stage(&mut self, ctx: &mut Context, area: Rect, t: f32) {
        // By whole pixels, or icons and letters would tremble against each other.
        let ppp = ctx.pixels_per_point;
        let whole = move |v: Vec2| vec2((v.x * ppp).round(), (v.y * ppp).round()) / ppp;
        region(ctx, "stage", area.translate(whole(vec2(0., 12. * (1. - t)))), |ui| {
            ui.opacity = t;
            let a = ui.available();
            if icon(ui, "down", sub(a, 0., 0., 40., 40.), Icon::ChevronDown, tr("Close player"), false) {
                self.v.expanded = false;
                self.v.fullscreen = false
            }
            let (label, uri) = (self.audio.context_label.clone(), self.audio.context_uri.clone());
            if !label.is_empty() && link_text_ex(ui, "from", sub(a, 48., 0., a.width() - 96., 40.), &self.source_line(), 14., Weight::Medium, MUTED).0 && !uri.is_empty() {
                self.v.expanded = false;
                self.open(ui.ctx, &uri)
            }
            let (b, gap, narrow) = columns(a);
            let (w, h) = (b.width(), b.height());
            // The cover above the controls, in a column of this width.
            let column = |col: f32, x: f32| {
                let z = col.min(h - DECK - 24.).max(80.);
                let top = (h - z - 24. - DECK) * 0.5;
                (sub(b, x * (col - z), top, z, z), sub(b, 0., top + z + 8., col, DECK))
            };
            let (art, deck) = if narrow {
                column(w, 0.5)
            } else {
                let z = (w * 0.46).min(h - 24.).min(640.);
                let deck = (w - z - gap).min(440.);
                let x = (w - z - gap - deck) * 0.5;
                // Most titles take one of the two lines, so the middle of the deck lies lower.
                (sub(b, x, (h - z) * 0.5, z, z), sub(b, x + z + gap, (h - DECK) * 0.5 - 16., deck, DECK))
            };
            let deck = Rect::from_min_size(whole(deck.min), vec2(deck.width(), DECK));
            self.stage_art(ui, art);
            self.deck(ui, deck)
        });
    }
    /// The art of the current track: its cover.
    pub fn now_art(&mut self, ui: &mut Ui, a: Rect) {
        self.now_cover(ui, a)
    }
    /// The artwork of the big player: a press plays or pauses.
    fn stage_art(&mut self, ui: &mut Ui, a: Rect) {
        self.now_art(ui, a);
        let r = hit(ui, "art", a, if self.audio.is_on() { tr("Pause") } else { tr("Play") }).0;
        if r.clicked() {
            self.toggle()
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
    }
    /// Title, artists, seek line, transport and tools, `DECK` high.
    fn deck(&mut self, ui: &mut Ui, a: Rect) {
        let w = a.width();
        let song = self.audio.now_playing.clone();
        let name = song.as_ref().map_or(tr("Nothing playing"), |t| {
            if t.title.is_empty() {
                tr("Untitled")
            } else {
                item_title(&t.uri, &t.title)
            }
        });
        let size = lerp(22., 28., ((w - 320.) / 80.).clamp(0., 1.)).round();
        let l = clamp(ui, name, size, Weight::Bold, w - 48., 2);
        // The title grows upwards, so everything under it stays put.
        ui.painter().text(vec2(a.left(), (a.top() + 72. - l.size.y).round()), &l, WHITE);
        let low = sub(a, 0., 76., w, 24.);
        if let Some(t) = &song {
            let about = sub(a, 0., 0., w, 100.);
            self.v.right_targets.push((about, Menu::track(t.clone(), None)));
            let low = if t.explicit {
                explicit_badge(ui, sub(low, 0., 0., 17., low.height()));
                sub(low, 24., 0., (low.width() - 24.).max(0.), low.height())
            } else {
                low
            };
            let menu = self.artist_line(ui, ui.make_id("stage-by"), low, t, 16.);
            if !menu
                && ui.ctx.input.secondary_clicked
                && ui.ctx.input.pointer.is_some_and(|p| about.contains(p))
                && !self.updater.visible()
                && self.v.artist_modal.is_none()
                && self.v.credits.is_none()
                && !self.dj.open
                && self.v.menu.is_none()
            {
                self.song_menu(ui.ctx)
            }
            self.heart(ui, "stage-like", sub(a, w - 38., 36., 38., 38.), t, 1.)
        } else {
            text(ui, low, tr("Press play for Liked Songs"), 16., Weight::Regular, MUTED)
        }
        if song.as_ref().is_some_and(|t| t.narration.is_some()) {
            self.v.seek = None;
        } else {
            self.progress(ui, sub(a, -4., 112., w + 8., 32.));
        }
        self.transport(ui, vec2(a.center().x, a.top() + 176.), if w < 300. { 0.9 } else { 1.1 });
        let y = 220.;
        self.volume(ui, sub(a, -6., y + 1., (w - 128.).min(170.), 34.));
        if icon(ui, "stage-next", sub(a, w - 72., y, 36., 36.), Icon::MusicQueue, tr("Queue"), self.v.pane == Pane::Queue) {
            self.flip(Pane::Queue)
        }
        self.more_button(ui, sub(a, w - 36., y, 36., 36.), true)
    }
}
