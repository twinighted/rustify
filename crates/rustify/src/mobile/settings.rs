//! Phone settings: six groups of switches, sliders and choices that write to
//! the same [`Extras`] and player as the desktop settings, plus the equalizer.

use super::screens::note;
use super::*;

pub(super) fn settings_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    let song = song_rgb(d);
    ui.space(4.0);
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Hover).rect;
    text_l(ui, 4.0, r.center().y, "Settings", 27.0, Weight::Bold, Color::WHITE);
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
                    grad(ui, rr, Corner::Capsule, Color::hex(0x2BE477), Color::hex(0x12B24A), vec2(0., 1.));
                    stroke(ui, rr.shrink(0.6), Corner::Capsule, 1.3, Color::white(0.6));
                    ui.painter().icon(vec2(rr.left() + 18.0, rr.center().y), 14.0, g.icon(), Color::black(0.9));
                    text_l(ui, rr.left() + 28.0, rr.center().y, label, 12.5, Weight::Bold, Color::black(0.9));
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
    text_l(ui, 6.0, r.center().y, label, 12.5, Weight::Bold, Color::hex(GREEN));
    ui.space(2.0);
}

/// A switch row. Returns true when it was tapped this frame.
pub(super) fn toggle_row(ui: &mut Ui, look: Look, key: &'static str, title: &str, desc: &str, on: bool) -> bool {
    let _ = look;
    let w = ui.available_width();
    let resp = ui.allocate_response(vec2(w, if desc.is_empty() { 52.0 } else { 64.0 }), Sense::Click);
    let r = resp.rect;
    if resp.held {
        fill(ui, r, Corner::Radius(18.0), Color::white(0.07));
    }
    let cy = r.center().y;
    let tx = r.left() + 6.0;
    let room = (w - 80.0).max(60.0);
    text_l(ui, tx, if desc.is_empty() { cy } else { cy - 10.0 }, &fit(title, ((room / 8.0) as usize).max(8)), 15.5, Weight::Semibold, Color::WHITE);
    if !desc.is_empty() {
        text_l(ui, tx, cy + 11.0, &fit(desc, ((room / 6.2) as usize).max(14)), 12.0, Weight::Regular, Color::white(0.58));
    }
    let track = rect(r.right() - 60.0, cy - 15.0, 52.0, 30.0);
    let t = ui.ctx.animate_bool(ui.make_id(("sw", key)), on, Tuning::SMOOTH).clamp(0.0, 1.0);
    fill(ui, track, Corner::Capsule, Color::white(0.16).lerp(Color::hex(GREEN), t));
    stroke(ui, track.shrink(0.6), Corner::Capsule, 1.2, Color::white(0.3 + 0.25 * t));
    let knob_x = track.left() + 15.0 + (track.width() - 30.0) * t;
    let knob = Rect::from_center_size(vec2(knob_x, track.center().y), vec2(24.0, 24.0));
    glow(ui, knob, Corner::Capsule, 5.0, Color::black(0.35));
    fill(ui, knob, Corner::Capsule, Color::white(0.96));
    resp.clicked()
}

/// A labelled slider. Returns true when the value changed this frame.
#[allow(clippy::too_many_arguments)]
fn slider_row(ui: &mut Ui, key: &'static str, title: &str, value: &mut f32, min: f32, max: f32, step: f32, text: &str) -> bool {
    let w = ui.available_width();
    let r = ui.allocate_response(vec2(w, 60.0), Sense::Hover).rect;
    text_l(ui, 6.0, r.top() + 16.0, &fit(title, 28), 15.0, Weight::Semibold, Color::WHITE);
    text_r(ui, r.right() - 6.0, r.top() + 16.0, text, 13.5, Weight::Semibold, Color::hex(GREEN));
    let sr = rect(r.left() + 2.0, r.top() + 28.0, w - 6.0, 30.0);
    let resp = ui.in_rect(ui.make_id(("sl", key)), sr, |ui| {
        ui.add(
            Slider::new(value, min..=max)
                .step(step)
                .width(sr.width())
                .tint(Color::hex(GREEN))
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
    if toggle_row(ui, look, "crossfade", "Crossfade", "Saved for a later update. Songs do not blend yet.", d.extra.crossfade) {
        d.extra.crossfade ^= true;
        d.save();
    }

    section(ui, "LOOK");
    if toggle_row(ui, look, "reduce", "Reduce animation", "Less motion in the interface.", d.extra.reduce) {
        d.extra.reduce ^= true;
        d.save();
    }
    if toggle_row(ui, look, "amoled", "AMOLED black when paused", "The background turns pure black while nothing plays.", d.extra.amoled_idle) {
        d.extra.amoled_idle ^= true;
        d.save();
    }
    if toggle_row(ui, look, "splash", "Splash animation", "Shows the liquid glass splash on a cold start.", d.extra.gpu_splash) {
        d.extra.gpu_splash ^= true;
        d.save();
    }

    section(ui, "LIBRARY AND SOUND");
    if action_row(ui, look, song_rgb(d), "eq", "Equalizer", Icon::Sliders) {
        m.pending_dest = Some(Dest::Equalizer);
    }
    if action_row(ui, look, song_rgb(d), "dl", "Downloads", Icon::Download) {
        m.pending_dest = Some(Dest::Downloads);
    }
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
                    stroke(ui, cc.expand(3.0), Corner::Capsule, 2.4, Color::WHITE);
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
    if toggle_row(ui, look, "freeze", "Freeze when paused", "The pulse holds still while music is paused.", d.extra.freeze_paused) {
        d.extra.freeze_paused ^= true;
        d.save();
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
    text_l(ui, card.left() + 16.0, card.top() + 22.0, "SHOWN ON HOME", 10.5, Weight::Semibold, Color::hex(GREEN));
    text_l(ui, card.left() + 16.0, card.top() + 46.0, &fit(&name, ((w - 40.0) / 10.0) as usize), 20.0, Weight::Bold, Color::WHITE);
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
    if toggle_row(ui, look, "tab-pulse", "Outline pulse", "The glass bar rim glows in the song colour.", d.extra.pulse_on) {
        d.extra.pulse_on ^= true;
        d.save();
    }
    if action_row(ui, look, song_rgb(d), "tab-reset", "Reset the glass bar", Icon::Refresh) {
        d.extra.bar_opacity = 88;
        d.extra.pulse_on = true;
        d.extra.pulse_auto = true;
        d.extra.pulse_speed = 100;
        d.extra.pulse_bright = 100;
        d.extra.freeze_paused = false;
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
    if action_row(ui, look, song_rgb(d), "a-eq", "Equalizer", Icon::Sliders) {
        m.pending_dest = Some(Dest::Equalizer);
    }
    if action_row(ui, look, song_rgb(d), "a-connect", "Spotify Connect", Icon::Devices) {
        m.pending_dest = Some(Dest::Connect);
    }
    if toggle_row(ui, look, "a-discord", "Discord status", "Shows the song you play on Discord.", d.extra.discord) {
        d.extra.discord ^= true;
        d.discord_changed();
        d.save();
    }
}

// ----- equalizer -----

pub(super) fn equalizer_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let _ = m;
    let w = ui.available_width();
    let song = song_rgb(d);
    ui.space(4.0);
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Hover).rect;
    text_l(ui, 4.0, r.center().y, "Equalizer", 27.0, Weight::Bold, Color::WHITE);
    ui.space(10.0);

    if toggle_row(ui, look, "eq-on", "Equalizer", "Shape the sound of every song on this phone.", d.extra.eq_enabled) {
        d.mobile_eq_enabled(!d.extra.eq_enabled);
    }

    section(ui, "PRESETS");
    let names: Vec<&str> = EQ_PRESETS.iter().map(|(n, _)| *n).collect();
    let sel = if d.extra.eq_preset >= EQ_PRESETS.len() { usize::MAX } else { d.extra.eq_preset };
    if d.extra.eq_preset >= EQ_PRESETS.len() {
        let l = ui.layout_text("Your own curve (Custom)", &TextStyle::new(12.5).weight(Weight::Semibold));
        let r = ui.allocate_response(vec2(w, l.size.y + 6.0), Sense::Hover).rect;
        ui.painter().text(vec2(r.left() + 6.0, r.top()), &l, Color::hex(GREEN));
    }
    if let Some(i) = chips_wrap(ui, look, song, "eq-preset", &names, sel) {
        d.mobile_eq_preset(i);
    }

    let pro = d.extra.eq_pro;
    if toggle_row(ui, look, "eq-pro", "Detailed bands", "Six wider bands for finer control.", pro) {
        d.mobile_eq_pro(!pro);
    }
    section(ui, if pro { "BANDS (DETAILED)" } else { "BANDS" });
    if pro {
        let labels = Desk::mobile_eq_detail_labels();
        let mut gains = d.extra.eq_detail;
        let mut change: Option<(usize, f32)> = None;
        for (i, label) in labels.iter().enumerate() {
            let mut v = gains.get(i).copied().unwrap_or(0.0);
            let txt = db_text(v);
            if slider_row(ui, eq_leak(i), &format!("{label} Hz"), &mut v, -18.0, 6.0, 0.5, &txt) {
                gains[i] = v;
                change = Some((i, v));
            }
        }
        if let Some((i, v)) = change {
            d.mobile_eq_detail(i, v);
        }
    } else {
        let labels = Desk::mobile_eq_labels();
        let mut change: Option<(usize, f32)> = None;
        for (i, label) in labels.iter().enumerate() {
            let mut v = d.extra.eq_gains.get(i).copied().unwrap_or(0.0);
            let txt = db_text(v);
            if slider_row(ui, eq_leak(i), &format!("{label} Hz"), &mut v, -18.0, 6.0, 0.5, &txt) {
                change = Some((i, v));
            }
        }
        if let Some((i, v)) = change {
            d.mobile_eq_gain(i, v);
        }
    }

    section(ui, "SOUND EFFECTS");
    let effects = Desk::mobile_eq_effects();
    let sel = d.mobile_eq_effect_index();
    if let Some(i) = chips_wrap(ui, look, song, "eq-effect", &effects, sel) {
        d.mobile_eq_effect(i as u8);
    }
    ui.space(10.0);
    note(ui, w - 8.0, "Changes apply to the song that is playing and are saved right away.");
}

fn eq_leak(i: usize) -> &'static str {
    // Six presets names plus a suffix keep slider ids stable and unique.
    const IDS: [&str; 12] = ["b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "b10", "b11"];
    IDS[i % 12]
}

fn db_text(v: f32) -> String {
    if v.abs() < 0.05 {
        "0 dB".to_owned()
    } else {
        format!("{:+} dB", (v * 10.0).round() / 10.0).replace('-', "−")
    }
}

/// Choice chips in rows of three that also serve long lists like presets.
fn chips_wrap(ui: &mut Ui, look: Look, song: u32, key: &'static str, labels: &[&str], selected: usize) -> Option<usize> {
    let w = ui.available_width();
    let gap = 8.0;
    let cw = (w - gap * 2.0) / 3.0;
    let mut out = None;
    let mut idx = 0usize;
    while idx < labels.len() {
        let row = ui.allocate_response(vec2(w, 42.0), Sense::Hover).rect;
        for k in 0..3 {
            let i = idx + k;
            if i >= labels.len() {
                break;
            }
            let rr = rect(row.left() + (cw + gap) * k as f32, row.top(), cw, 40.0);
            let on = i == selected;
            let resp = ui.interact(ui.make_id((key, i)), rr, Sense::Click);
            if on {
                grad(ui, rr, Corner::Capsule, Color::white(0.32), Color::hex(song).alpha(0.45), vec2(0., 1.));
                stroke(ui, rr.shrink(0.6), Corner::Capsule, 1.3, Color::white(0.62));
                text_c(ui, rr, &fit(labels[i], 16), 12.5, Weight::Bold, Color::WHITE);
            } else {
                let mat = glass_mat(look, Material::CLEAR, Some(Color::hex(song).alpha(0.12)), 0.8);
                glass_at(ui, ui.make_id(("cw", key, i)), rr, Corner::Capsule, mat, 1.0);
                stroke(ui, rr.shrink(0.65), Corner::Capsule, 1.1, Color::white(0.3));
                text_c(ui, rr, &fit(labels[i], 16), 12.5, Weight::Medium, Color::white(0.8));
            }
            if resp.clicked() && !on {
                out = Some(i);
            }
        }
        idx += 3;
        ui.space(4.0);
    }
    out
}
