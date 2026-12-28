//! The appearance settings of the interface: zoom, app icon, covers, and how busy motion keeps
//! the graphics card and the processor.
use super::*;
use library::{settings_hit_any, settings_mark};

impl Desk {
    /// What the search of the settings finds of all that.
    pub fn found_appearance(&mut self, ui: &mut Ui) {
        self.look_of_all(ui);
        self.performance(ui)
    }
    /// Whether the search of the settings leaves a line with these words. It counts as found then.
    fn finds(&self, words: &[&str]) -> bool {
        let query = self.v.settings_query.trim();
        if query.is_empty() {
            return true;
        }
        let words: Vec<_> = words.iter().copied().filter(|w| !w.is_empty()).collect();
        let found = settings_hit_any(query, &words);
        if found {
            settings_mark()
        }
        found
    }
    /// A sentence below a setting. The search leaves it out.
    fn say(&self, ui: &mut Ui, s: &str) {
        if !s.is_empty() && self.v.settings_query.trim().is_empty() {
            ui.styled_text(s, TextStyle::new(14.).wrap(ui.available_width()), muted_color());
        }
    }
    fn look_of_all(&mut self, ui: &mut Ui) {
        if self.finds(&["Zoom level", "zoom", "scale"]) {
            self.zoom_level(ui)
        }
        if icons::TO_CHOOSE && self.finds(&["App icon", "icon", "logo", "Glass", "Dark", "Graphite", "Silver", "Midnight", "Classic"]) {
            self.app_icon(ui)
        }
        if self.setting_switch(ui, tr("Library as covers only"), self.extra.compact) {
            let next = !self.extra.compact;
            self.fold_library(next)
        }
        let labels = ArtworkQuality::ALL.map(|q| tr(q.label()));
        if let Some(b) = self.setting_of(ui, tr("Artwork quality"), &labels) {
            let mut quality = self.extra.artwork as usize;
            if ui.in_rect("artwork-quality", b, |ui| ui.add(Segmented::new(&mut quality, &labels).width(b.width()))).changed() {
                self.set_artwork(ui.ctx, ArtworkQuality::ALL[quality])
            }
        }
        self.say(
            ui,
            match self.extra.artwork {
                ArtworkQuality::Low => tr("Loads the smallest covers. Saves traffic and memory, but looks soft."),
                ArtworkQuality::Default => tr("Loads covers as large as they are shown."),
                ArtworkQuality::Highest => tr("Loads the original of large covers, up to 700 KB each."),
            },
        )
    }
    fn performance(&mut self, ui: &mut Ui) {
        const LIMITS: [FpsLimit; 3] = [FpsLimit::Fps60, FpsLimit::Fps90, FpsLimit::Adaptive];
        let labels = [tr("60 fps"), tr("90 fps"), tr("Adaptive")];
        if let Some(b) = self.setting_of(ui, tr("Frame rate limit"), &labels) {
            let mut limit = LIMITS.iter().position(|l| *l == self.extra.fps_limit).unwrap_or(2);
            if ui.in_rect("fps-limit", b, |ui| ui.add(Segmented::new(&mut limit, &labels).width(b.width()))).changed() {
                self.extra.fps_limit = LIMITS[limit];
                self.save()
            }
        }
        self.say(ui, tr("Adaptive follows the display refresh rate."));
        if self.setting_switch(ui, tr("Automatic performance"), !self.extra.no_tune) {
            self.extra.no_tune ^= true;
            self.pace = Default::default();
            self.save()
        }
        self.say(ui, tr("Measures how busy motion keeps the graphics card and the processor, and leaves out what you can’t see: first frames above 60 per second, then the smallest details."));
        if self.setting_switch(ui, tr("Energy saver, 30 fps"), self.extra.eco) {
            self.extra.eco ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Reduce motion"), self.extra.reduce) {
            self.extra.reduce ^= true;
            self.save()
        }
    }
}
