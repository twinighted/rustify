//! Podcasts: what a show and an episode say about themselves.
use super::*;
use podcast::Episode;

/// What was played shorter than this was not begun, and what has no more than that left is over.
const BEGUN: u64 = 5_000;
const OVER: u64 = 15_000;
/// How many episodes are remembered.
const HEARD: usize = 500;

/// How far an episode was played here. Spotify is not told, but knows what was played elsewhere.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Heard {
    pub ms: u64,
    pub done: bool,
    /// What Spotify said at that time. Once it says something else, that is newer.
    pub told: Option<(u64, bool)>,
    /// When it was played, since 1970.
    pub at: u64,
}

/// Takes over that Spotify says `now` of an episode.
fn learn(heard: &mut HashMap<String, Heard>, uri: &str, now: (u64, bool)) {
    match heard.get_mut(uri) {
        Some(h) if h.told.is_none() => h.told = Some(now),
        Some(h) if h.told != Some(now) => {
            heard.remove(uri);
        }
        _ => (),
    }
}

impl Desk {
    /// How far an episode was played, and whether to the end.
    fn heard(&self, uri: &str) -> (u64, bool) {
        self.extra.heard.get(uri).map(|h| (h.ms, h.done)).or_else(|| self.v.told.get(uri).copied()).unwrap_or_default()
    }
    /// Where an episode goes on that was not played to its end.
    fn goes_on(&self, uri: &str) -> Option<u64> {
        let (ms, done) = self.heard(uri);
        (!done && ms >= BEGUN).then_some(ms)
    }
    /// What has just been asked to play goes on where it stopped, if it is an episode.
    pub fn go_on_from(&mut self, uri: &str) {
        self.v.hears = uri.to_owned();
        if let Some(ms) = self.goes_on(uri) {
            self.player.seek_ms(ms)
        }
    }
    /// Takes over how far the episodes of a page were played by what Spotify says.
    pub fn learn_heard(&mut self, p: &Page) {
        let episodes = match p {
            Page::Show(s, _) => s.episodes.as_slice(),
            Page::Episode(e) => std::slice::from_ref(e),
            _ => return,
        };
        for e in episodes {
            let now = (e.played_ms, e.finished);
            self.v.told.insert(e.uri.clone(), now);
            learn(&mut self.extra.heard, &e.uri, now)
        }
    }
    /// Keeps how far the episode that plays here has come. One that the queue came to goes on too.
    pub fn remember_heard(&mut self) {
        let l = self.local.clone();
        let Some(t) = l.now_playing.as_ref().filter(|_| l.is_playing() && !l.audio_loading) else { return };
        let speech = rustify_player::is_speech(t);
        if t.uri != self.v.hears {
            self.v.hears = t.uri.clone();
            if let Some(ms) = self.goes_on(&t.uri).filter(|_| speech && l.position_ms < BEGUN) {
                return self.player.seek_ms(ms);
            }
        }
        let ms = l.position_ms / 1000 * 1000;
        let old = self.extra.heard.get(&t.uri);
        if !speech || ms < BEGUN || old.is_some_and(|h| h.ms == ms) {
            return;
        }
        let told = self.v.told.get(&t.uri).copied().or(old.and_then(|h| h.told));
        let now = Heard { ms, done: ms + OVER >= l.duration_ms, told, at: session::now_ms() };
        self.extra.heard.insert(t.uri.clone(), now);
        if self.extra.heard.len() > HEARD {
            let oldest = self.extra.heard.iter().min_by_key(|(_, h)| h.at).map(|(uri, _)| uri.clone());
            self.extra.heard.remove(&oldest.unwrap_or_default());
        }
    }
    /// How long an episode is or how much of it is left, and the part that was played, which is there as
    /// soon as it plays.
    pub fn episode_left(&self, e: &Episode) -> (String, Option<f32>) {
        let on = self.current(&e.uri);
        let (ms, done) = if on { (self.audio.position_ms, false) } else { self.heard(&e.uri) };
        if done {
            return (tr("Finished").into(), None);
        }
        if e.duration_ms == 0 || !on && ms < BEGUN {
            return (format_duration_long(e.duration_ms), None);
        }
        // The last minute is still one.
        let left = e.duration_ms.saturating_sub(ms).div_ceil(60_000).max(1) * 60_000;
        (tf("{time} left", &[("time", &format_duration_long(left))]), Some((ms as f32 / e.duration_ms as f32).min(1.)))
    }
}

#[test]
fn what_spotify_says_later_is_newer() {
    let mut heard: HashMap<String, Heard> = [("a".to_owned(), Heard { ms: 60_000, ..Default::default() })].into();
    learn(&mut heard, "a", (0, false));
    learn(&mut heard, "a", (0, false));
    assert_eq!(heard["a"], Heard { ms: 60_000, told: Some((0, false)), ..Default::default() }, "nothing new");
    learn(&mut heard, "a", (90_000, false));
    assert!(heard.is_empty(), "it went on elsewhere");
}
