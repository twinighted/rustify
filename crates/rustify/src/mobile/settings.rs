//! Phone settings: six groups of switches, sliders and choices that write to
//! the same [`Extras`] and player as the desktop settings, plus the phone's
//! custom CSS editor.

use super::screens::note;
use super::*;

pub(super) fn settings_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    let song = song_rgb(d);
    ui.space(4.0);
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Hover).rect;
    text_l(ui, 4.0, r.center().y, "Settings", 27.0, Weight::Bold, ink());
    ui.space(10.0);

    // Group chips in a horizontal strip.
    let mut picked: Option<Group> = None;
    ScrollArea::horizontal().id("set-groups").height(42.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            for g in Group::ALL {
                let label = g.label();
                let tw = 42.0 + label.len() as f32 * 7.4;
                let resp = ui.allocate_response(vec2(tw, 38.0), Sense::Click);
                let rr = resp.rect;
                if m.group == g {
                    let (a, b) = accent_grad(false);
                    grad(ui, rr, Corner::Capsule, a, b, vec2(0., 1.));
                    stroke(ui, rr.shrink(0.6), Corner::Capsule, 1.3, Color::white(0.6));
                    let fg = accent_ink();
                    ui.painter().icon(vec2(rr.left() + 18.0, rr.center().y), 14.0, g.icon(), fg);
                    text_l(ui, rr.left() + 28.0, rr.center().y, label, 12.5, Weight::Bold, fg);
                } else {
                    let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.16)), 0.85);
                    glass_at(ui, ui.make_id(("set-g", g as u8)), rr, Corner::Capsule, mat, 1.0);
                    stroke(ui, rr.shrink(0.7), Corner::Capsule, 1.2, Color::white(0.3));
                    ui.painter().icon(vec2(rr.left() + 18.0, rr.center().y), 14.0, g.icon(), Color::white(0.7));
                    text_l(ui, rr.left() + 28.0, rr.center().y, label, 12.5, Weight::Semibold, Color::white(0.86));
                }
                if resp.clicked() {
                    picked = Some(g);
                }
            }
        });
    });
    if let Some(g) = picked {
        m.group = g;
    }
    ui.space(10.0);

    match m.group {
        Group::Playback => playback_group(ui, m, d, look),
        Group::Glass => glass_group(ui, m, d, look, song),
        Group::Shortcut => shortcut_group(ui, m, d, look, song),
        Group::Performance => performance_group(ui, m, d, look),
        Group::TabBar => tab_group(ui, m, d, look, song),
        Group::Audio => audio_group(ui, m, d, look, song),
    }
}

// ----- controls -----

fn section(ui: &mut Ui, label: &str) {
    let w = ui.available_width();
    ui.space(8.0);
    let r = ui.allocate_response(vec2(w, 26.0), Sense::Hover).rect;
    text_l(ui, 6.0, r.center().y, label, 12.5, Weight::Bold, accent());
    ui.space(2.0);
}

/// A switch row. Returns true when it was tapped this frame.
pub(super) fn toggle_row(ui: &mut Ui, _look: Look, key: &'static str, title: &str, desc: &str, on: bool) -> bool {
    let w = ui.available_width();
    let resp = ui.allocate_response(vec2(w, if desc.is_empty() { 52.0 } else { 64.0 }), Sense::Click);
    let r = resp.rect;
    if resp.held {
        fill(ui, r, Corner::Radius(18.0), Color::white(0.07));
    }
    let cy = r.center().y;
    let tx = r.left() + 6.0;
    let room = (w - 80.0).max(60.0);
    text_l(ui, tx, if desc.is_empty() { cy } else { cy - 10.0 }, &fit(title, ((room / 8.0) as usize).max(8)), 15.5, Weight::Semibold, ink());
    if !desc.is_empty() {
        text_l(ui, tx, cy + 11.0, &fit(desc, ((room / 6.2) as usize).max(14)), 12.0, Weight::Regular, Color::white(0.58));
    }
    let track = rect(r.right() - 60.0, cy - 15.0, 52.0, 30.0);
    let t = ui.ctx.animate_bool(ui.make_id(("sw", key)), on, Tuning::SMOOTH).clamp(0.0, 1.0);
    if t > 0.05 {
        glow(ui, track, Corner::Capsule, 10.0, accent().alpha(0.32 * t));
    }
    fill(ui, track, Corner::Capsule, Color::black(0.28).lerp(accent(), t));
    stroke(ui, track.shrink(0.6), Corner::Capsule, 1.2, Color::white(0.3 + 0.25 * t));
    let knob_x = track.left() + 15.0 + (track.width() - 30.0) * t;
    let knob = Rect::from_center_size(vec2(knob_x, track.center().y), vec2(24.0, 24.0));
    glow(ui, knob, Corner::Capsule, 5.0, Color::black(0.35));
    grad(ui, knob, Corner::Capsule, Color::WHITE, Color::white(0.82), vec2(0.0, 1.0));
    stroke(ui, knob.shrink(0.7), Corner::Capsule, 1.0, Color::white(0.9));
    resp.clicked()
}

/// A labelled slider. Returns true when the value changed this frame.
#[allow(clippy::too_many_arguments)]
fn slider_row(ui: &mut Ui, key: &'static str, title: &str, value: &mut f32, min: f32, max: f32, step: f32, text: &str) -> bool {
    let w = ui.available_width();
    let r = ui.allocate_response(vec2(w, 60.0), Sense::Hover).rect;
    text_l(ui, 6.0, r.top() + 16.0, &fit(title, 28), 15.0, Weight::Semibold, ink());
    text_r(ui, r.right() - 6.0, r.top() + 16.0, text, 13.5, Weight::Semibold, accent());
    let sr = rect(r.left() + 2.0, r.top() + 28.0, w - 6.0, 30.0);
    let back = rect(sr.left(), sr.top() + 4.0, sr.width(), sr.height() - 8.0);
    grad(ui, back, Corner::Capsule, Color::white(0.10), Color::white(0.04), vec2(0.0, 1.0));
    stroke(ui, back.shrink(0.6), Corner::Capsule, 1.0, Color::white(0.22));
    let resp = ui.in_rect(ui.make_id(("sl", key)), sr, |ui| {
        ui.add(
            Slider::new(value, min..=max)
                .step(step)
                .width(sr.width())
                .tint(accent())
                .track_color(Color::white(0.18)),
        )
    });
    resp.changed()
}

/// A full-width action pill with an icon. Returns true when tapped.
fn action_row(ui: &mut Ui, look: Look, song: u32, key: &'static str, label: &str, icon: Icon) -> bool {
    let w = ui.available_width();
    let slot = ui.allocate_response(vec2(w, 50.0), Sense::Hover).rect;
    if pill_button(ui, ui.make_id(("action", key)), slot.shrink(2.0), label, Some(icon), PillKind::Glass, Some(song), look) {
        return true;
    }
    false
}

fn percent(v: f32) -> String {
    format!("{}%", v.round() as i32)
}

// ----- groups -----

fn playback_group(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let _ = look;
    section(ui, "PLAYBACK");
    if toggle_row(ui, look, "autoplay", "Autoplay", "Similar songs go on after the last one.", d.audio.autoplay) {
        d.player.set_autoplay(!d.audio.autoplay);
        d.save();
    }
    let smart = !d.extra.no_smart_shuffle;
    if toggle_row(ui, look, "smart", "Smart Shuffle", "Mixes similar songs into shuffled playlists.", smart) {
        d.extra.no_smart_shuffle ^= true;
        if d.extra.no_smart_shuffle {
            d.player.set_smart_shuffle(false);
        }
        d.save();
    }
    if toggle_row(ui, look, "advance", "Auto-advance", "Songs of the same list play one after another.", d.audio.auto_advance) {
        d.player.set_auto_advance(!d.audio.auto_advance);
    }
    section(ui, "LOOK");
    if toggle_row(ui, look, "amoled", "AMOLED black when paused", "The background turns pure black while nothing plays.", d.extra.amoled_idle) {
        d.extra.amoled_idle ^= true;
        d.save();
    }

    section(ui, "LIBRARY AND SOUND");
    if action_row(ui, look, song_rgb(d), "dl", "Downloads", Icon::Download) {
        m.pending_dest = Some(Dest::Downloads);
    }
    // Discord has no local socket on a phone, so the switch is desktop only.
    if !cfg!(target_os = "android") {
        if toggle_row(ui, look, "discord", "Discord status", "Shows the song you play on Discord.", d.extra.discord) {
            d.extra.discord ^= true;
            d.discord_changed();
            d.save();
        }
        if d.extra.discord {
            let labels = ["Rustify", "Spotify"];
            let sel = if d.extra.discord_source == DiscordSource::Spotify { 1 } else { 0 };
            if let Some(i) = chips(ui, look, song_rgb(d), "discord-src", &labels, sel) {
                let next = if i == 1 { DiscordSource::Spotify } else { DiscordSource::Rustify };
                if next != d.extra.discord_source {
                    d.extra.discord_source = next;
                    d.discord_changed();
                    d.save();
                }
            }
        }
    }

    section(ui, "CUSTOMIZE");
    if action_row(ui, look, song_rgb(d), "css", "Custom CSS", Icon::Palette) {
        m.pending_dest = Some(Dest::Css);
    }
    if action_row(ui, look, song_rgb(d), "proxy", "Proxy", Icon::Globe) {
        m.proxy_open = true;
    }

    section(ui, "APP");
    if action_row(ui, look, song_rgb(d), "notif", "Allow notifications", Icon::Bell) {
        ask_notifications();
    }
    if action_row(ui, look, song_rgb(d), "appset", "App settings", Icon::Gear) {
        open_settings();
    }
    if action_row(ui, look, song_rgb(d), "signout", "Sign out", Icon::User) {
        d.v.logout = true;
        d.save();
    }
}

fn ask_notifications() {
    #[cfg(target_os = "android")]
    crate::android::request_notifications();
}
fn open_settings() {
    #[cfg(target_os = "android")]
    crate::android::open_app_settings();
}

const SWATCHES: [u32; 7] = [0x1ED760, 0x5FA8FF, 0xB98CFF, 0xFF5FA2, 0xFFB347, 0xFF4D4D, 0xFFFFFF];

fn glass_group(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, song: u32) {
    let _ = (m, song);
    let mut opacity = d.extra.bar_opacity as f32;
    let txt = percent(opacity);
    if slider_row(ui, "bar-opacity", "Glass opacity", &mut opacity, 45.0, 100.0, 1.0, &txt) {
        d.extra.bar_opacity = opacity.round().clamp(45.0, 100.0) as u8;
        d.save();
    }
    let mut outline = d.extra.outline_opacity as f32;
    let otxt = percent(outline);
    if slider_row(ui, "outline-opacity", "Outline opacity", &mut outline, 20.0, 100.0, 1.0, &otxt) {
        d.extra.outline_opacity = outline.round().clamp(20.0, 100.0) as u8;
        d.save();
    }
    if toggle_row(ui, look, "pulse", "Outline pulse", "The glass bar rim glows in the song colour.", d.extra.pulse_on) {
        d.extra.pulse_on ^= true;
        d.save();
    }
    if d.extra.pulse_on {
        if toggle_row(ui, look, "pulse-auto", "Follow song colour", "Off: use the colour picked below.", d.extra.pulse_auto) {
            d.extra.pulse_auto ^= true;
            d.save();
        }
        if !d.extra.pulse_auto {
            let w = ui.available_width();
            let row = ui.allocate_response(vec2(w, 54.0), Sense::Hover).rect;
            let sw = 34.0;
            let gap = 10.0;
            let total = SWATCHES.len() as f32 * sw + (SWATCHES.len() as f32 - 1.0) * gap;
            let mut x = row.center().x - total * 0.5;
            for c in SWATCHES {
                let cc = rect(x, row.center().y - sw * 0.5, sw, sw);
                let resp = ui.interact(ui.make_id(("swatch", c)), cc, Sense::Click);
                fill(ui, cc, Corner::Capsule, Color::hex(c));
                if d.extra.pulse_color & 0xFFFFFF == c {
                    stroke(ui, cc.expand(3.0), Corner::Capsule, 2.4, ink());
                    ui.painter().icon(cc.center(), 18.0, Icon::Check, if c == 0xFFFFFF { Color::black(0.85) } else { Color::black(0.8) });
                } else {
                    stroke(ui, cc, Corner::Capsule, 1.2, Color::white(0.35));
                }
                if resp.clicked() {
                    d.extra.pulse_color = c;
                    d.save();
                }
                x += sw + gap;
            }
        }
        let mut speed = d.extra.pulse_speed as f32;
        let st = format!("{:.2}×", speed / 100.0);
        if slider_row(ui, "pulse-speed", "Pulse speed", &mut speed, 25.0, 200.0, 5.0, &st) {
            d.extra.pulse_speed = speed.round().clamp(25.0, 200.0) as u8;
            d.save();
        }
        let mut bright = d.extra.pulse_bright as f32;
        let txt = percent(bright);
        if slider_row(ui, "pulse-bright", "Pulse brightness", &mut bright, 30.0, 150.0, 5.0, &txt) {
            d.extra.pulse_bright = bright.round().clamp(30.0, 150.0) as u8;
            d.save();
        }
    }
}

fn shortcut_group(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, song: u32) {
    let _ = song;
    let (uri, name) = super::screens::pinned_target_pub(d);
    let w = ui.available_width();
    let card = ui.allocate_response(vec2(w, 86.0), Sense::Hover).rect;
    let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(song_rgb(d)).alpha(0.3)), 0.9);
    glass_at(ui, ui.make_id("pin-preview"), card, Corner::Radius(24.0), mat, 1.0);
    stroke(ui, card.shrink(0.7), Corner::Radius(23.5), 1.2, Color::white(0.34));
    text_l(ui, card.left() + 16.0, card.top() + 22.0, "SHOWN ON HOME", 10.5, Weight::Semibold, accent());
    text_l(ui, card.left() + 16.0, card.top() + 46.0, &fit(&name, ((w - 40.0) / 10.0) as usize), 20.0, Weight::Bold, ink());
    text_l(ui, card.left() + 16.0, card.top() + 68.0, &fit(&uri, ((w - 40.0) / 6.4) as usize), 11.5, Weight::Medium, Color::white(0.55));
    ui.space(8.0);
    if action_row(ui, look, song_rgb(d), "pin-choose", "Change playlist", Icon::Pin) {
        m.pending_dest = Some(Dest::PickPinned);
    }
    if d.extra.pinned_playlist.is_some() {
        if action_row(ui, look, song_rgb(d), "pin-clear", "Use the first playlist", Icon::Close) {
            d.extra.pinned_playlist = None;
            d.save();
        }
    }
    note(ui, w - 8.0, "The Home shortcut shows this playlist with three songs that play right from the panel.");
}

fn performance_group(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let _ = m;
    section(ui, "MOTION");
    if toggle_row(ui, look, "p-reduce", "Reduce animation", "Less motion everywhere. The pulse holds still.", d.extra.reduce) {
        d.extra.reduce ^= true;
        d.save();
    }
    if toggle_row(ui, look, "p-blur", "Reduce dynamic blur", "The bar behind the glass is not blurred while you drag.", d.extra.reduce_blur) {
        d.extra.reduce_blur ^= true;
        d.save();
    }
    if toggle_row(ui, look, "p-blend", "Disable blend effects", "The glass does not bend or spread light behind it.", d.extra.no_blend) {
        d.extra.no_blend ^= true;
        d.save();
    }
    if toggle_row(ui, look, "p-splash", "Splash animation", "Shows the liquid glass splash on a cold start.", d.extra.gpu_splash) {
        d.extra.gpu_splash ^= true;
        d.save();
    }
    let w = ui.available_width();
    note(ui, w - 8.0, "Playback stays the same. While nothing moves on screen the app draws no frames, so it does not use the processor or the battery.");
}

fn tab_group(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, song: u32) {
    let _ = (m, song);
    if toggle_row(ui, look, "tab-labels", "Labels on tabs", "Show the name under each tab icon.", d.extra.tab_labels) {
        d.extra.tab_labels ^= true;
        d.save();
    }
    let mut opacity = d.extra.bar_opacity as f32;
    let txt = percent(opacity);
    if slider_row(ui, "tab-opacity", "Glass opacity", &mut opacity, 45.0, 100.0, 1.0, &txt) {
        d.extra.bar_opacity = opacity.round().clamp(45.0, 100.0) as u8;
        d.save();
    }
    let mut outline = d.extra.outline_opacity as f32;
    let otxt = percent(outline);
    if slider_row(ui, "tab-outline", "Outline opacity", &mut outline, 20.0, 100.0, 1.0, &otxt) {
        d.extra.outline_opacity = outline.round().clamp(20.0, 100.0) as u8;
        d.save();
    }
    if toggle_row(ui, look, "tab-pulse", "Outline pulse", "The glass bar rim glows in the song colour.", d.extra.pulse_on) {
        d.extra.pulse_on ^= true;
        d.save();
    }
    if action_row(ui, look, song_rgb(d), "tab-reset", "Reset the glass bar", Icon::Refresh) {
        d.extra.bar_opacity = 88;
        d.extra.outline_opacity = 100;
        d.extra.pulse_on = true;
        d.extra.pulse_auto = true;
        d.extra.pulse_speed = 100;
        d.extra.pulse_bright = 100;
        d.extra.tab_labels = true;
        d.save();
    }
    note(ui, ui.available_width() - 8.0, "Hold and drag the bar to slide the bubble: the glass bends more and blurs only the strip right behind it.");
}

fn audio_group(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, song: u32) {
    let _ = song;
    section(ui, "STREAMING");
    let labels: Vec<&str> = AudioQuality::ALL.iter().map(|q| q.label()).collect();
    if let Some(i) = chips(ui, look, song_rgb(d), "stream-q", &labels, d.extra.audio_quality.index()) {
        let next = AudioQuality::from_index(i);
        if next != d.extra.audio_quality {
            d.extra.audio_quality = next;
            rustify_core::spclient::set_audio_quality(next);
            d.save();
            if d.audio.now_playing.is_some() {
                d.player.reload_audio();
            }
        }
    }
    note(ui, ui.available_width() - 8.0, d.extra.audio_quality.detail());

    section(ui, "DOWNLOADS");
    let dl_labels: Vec<&str> = AudioQuality::ALL.iter().map(|q| q.label()).collect();
    if let Some(i) = chips(ui, look, song_rgb(d), "dl-q", &dl_labels, d.extra.download_quality.index()) {
        let next = AudioQuality::from_index(i);
        if next != d.extra.download_quality {
            d.extra.download_quality = next;
            d.save();
        }
    }
    note(ui, ui.available_width() - 8.0, "Quality for songs saved on this phone. Higher quality uses more space.");

    section(ui, "LOUDNESS");
    if toggle_row(ui, look, "normalize", "Normalize volume", "Songs play at the same loudness.", !d.extra.no_normalize) {
        d.extra.no_normalize ^= true;
        d.player.normalize(d.extra.normalized());
        d.save();
    }
    if !d.extra.no_normalize {
        let levels = ["Loud", "Normal", "Quiet"];
        let sel = match d.extra.volume_level {
            VolumeLevel::Loud => 0,
            VolumeLevel::Normal => 1,
            VolumeLevel::Quiet => 2,
        };
        if let Some(i) = chips(ui, look, song_rgb(d), "vol-level", &levels, sel) {
            let next = match i {
                0 => VolumeLevel::Loud,
                2 => VolumeLevel::Quiet,
                _ => VolumeLevel::Normal,
            };
            if next != d.extra.volume_level {
                d.extra.volume_level = next;
                d.player.normalize(d.extra.normalized());
                d.save();
            }
        }
    }

    section(ui, "TOOLS");
    if action_row(ui, look, song_rgb(d), "a-connect", "Spotify Connect", Icon::Devices) {
        m.pending_dest = Some(Dest::Connect);
    }
    // Discord has no local socket on a phone, so the switch is desktop only.
    if !cfg!(target_os = "android")
        && toggle_row(ui, look, "a-discord", "Discord status", "Shows the song you play on Discord.", d.extra.discord)
    {
        d.extra.discord ^= true;
        d.discord_changed();
        d.save();
    }
}

// ----- custom CSS -----

/// The phone's editor for the same style sheet the desktop reads. Saving writes
/// `custom.css` and asks for one reload: no watcher thread runs on the phone.
pub(super) fn css_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    let song = song_rgb(d);
    ui.space(4.0);
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Hover).rect;
    text_l(ui, 4.0, r.center().y, "Custom CSS", 27.0, Weight::Bold, ink());
    ui.space(10.0);

    let path = crate::css::default_css_path();
    if !m.css_loaded {
        m.css_loaded = true;
        m.css_draft = std::fs::read_to_string(&path).unwrap_or_else(|_| crate::css::template().to_owned());
    }

    if toggle_row(ui, look, "css-on", "Custom CSS", "Use your own colours and glass settings.", d.extra.custom_css) {
        d.extra.custom_css ^= true;
        d.save();
        m.css_reload = true;
    }

    section(ui, "PRESETS");
    let presets: [(&str, &str, &str); 4] = [
        ("css-preset-default", "Default", crate::css::template()),
        ("css-preset-black", "True Black", include_str!("../../../../themes/true-black.css")),
        ("css-preset-dracula", "Dracula", include_str!("../../../../themes/dracula.css")),
        ("css-preset-nord", "Nord", include_str!("../../../../themes/nord.css")),
    ];
    for (id, name, css) in presets {
        if action_row(ui, look, song, id, name, Icon::Palette) {
            m.css_draft = css.to_owned();
            let saved = path.parent().map_or(true, |p| std::fs::create_dir_all(p).is_ok())
                && std::fs::write(&path, &m.css_draft).is_ok();
            if saved {
                d.extra.custom_css = true;
                d.save();
                m.css_reload = true;
                let _ = ui.ctx.toast(Some(Icon::Check), &format!("{name} applied."));
            } else {
                let _ = ui.ctx.toast(Some(Icon::Warning), "Couldn't save the style sheet. Check disk space.");
            }
        }
    }
    section(ui, "STYLE SHEET");
    if action_row(ui, look, song, "css-example", "Load the example", Icon::Refresh) {
        m.css_draft = crate::css::template().to_owned();
    }
    ui.space(6.0);
    let chars = m.css_draft.chars().count();
    note(ui, w - 8.0, &format!("{chars} characters. CSS variables such as --accent, --bg-top, --bg-bottom, --text, --radius and --blur change the look. Other desktop variables are ignored here."));

    // The editor: a glass card with a multi-line text field inside a scroll view.
    let editor_h = 260.0;
    let card = ui.allocate_response(vec2(w, editor_h + 16.0), Sense::Hover).rect;
    let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.16)), 0.9);
    glass_at(ui, ui.make_id("css-card"), card, Corner::Radius(24.0), mat, 1.0);
    stroke(ui, card.shrink(0.75), Corner::Radius(23.5), 1.2, Color::white(0.34));
    let field = rect(card.left() + 10.0, card.top() + 8.0, card.width() - 20.0, card.height() - 16.0);
    ui.in_rect("css-edit", field, |ui| {
        ScrollArea::new().id("css-edit-scroll").show(ui, |ui| {
            ui.add(
                TextEdit::new(&mut m.css_draft)
                    .bare()
                    .rows(18)
                    .hint(":root { --accent: #1ed760; }")
                    .width(field.width() - 6.0),
            );
        });
    });
    ui.space(10.0);

    let (_, unknown) = crate::css::parse_css_with_stats(&m.css_draft);
    if unknown > 0 {
        note(ui, w - 8.0, &format!("{unknown} line(s) use names this version does not know. They are kept but not applied."));
        ui.space(4.0);
    }

    if action_row(ui, look, song, "css-save", "Save and apply", Icon::Check) {
        let saved = path
            .parent()
            .map_or(true, |p| std::fs::create_dir_all(p).is_ok())
            && std::fs::write(&path, &m.css_draft).is_ok();
        if saved {
            d.extra.custom_css = true;
            d.save();
            m.css_reload = true;
            let _ = ui.ctx.toast(Some(Icon::Check), "Custom CSS saved and applied.");
        } else {
            let _ = ui.ctx.toast(Some(Icon::Warning), "Couldn't save the style sheet. Check disk space.");
        }
    }
    note(ui, w - 8.0, "The same file works in Rustify on a computer: custom.css in the app's config folder.");
}
