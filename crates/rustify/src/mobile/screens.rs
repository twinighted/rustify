//! Browsable phone pages: Home, Search, Library, every loaded [`Page`] variant
//! and the phone-only pages that drive the same [`Desk`] data as the desktop.

use super::settings::toggle_row;
use super::*;

pub(super) fn page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let dest = m.stack.last().cloned();
    let key = match &dest {
        None => match m.tab {
            Tab::Home => "home".to_owned(),
            Tab::Search => format!("search:{}", m.search_active.clone().unwrap_or_default()),
            Tab::Library => "library".to_owned(),
        },
        Some(Dest::Route(r)) => format!("route:{r:?}"),
        Some(Dest::Downloads) => "downloads".to_owned(),
        Some(Dest::Equalizer) => "equalizer".to_owned(),
        Some(Dest::Connect) => "connect".to_owned(),
        Some(Dest::PickPinned) => "pinned".to_owned(),
    };
    let scroll_id: &'static str = match &dest {
        None => match m.tab {
            Tab::Home => "scroll-home",
            Tab::Search => "scroll-search",
            Tab::Library => "scroll-library",
        },
        Some(Dest::Downloads) => "scroll-downloads",
        Some(Dest::Equalizer) => "scroll-eq",
        Some(Dest::Connect) => "scroll-connect",
        Some(Dest::PickPinned) => "scroll-pin",
        Some(Dest::Route(_)) => "scroll-route",
    };
    if m.scroll_key != key {
        m.scroll_key = key;
        rust_glass::widgets::scroll::set_scroll_offset(ui, scroll_id, vec2(0.0, 0.0));
    }
    ScrollArea::new().id(scroll_id).fade(0.0, 22.0).show(ui, |ui| {
        match &dest {
            None => match m.tab {
                Tab::Home => home(ui, m, d, look),
                Tab::Search => search(ui, m, d, look),
                Tab::Library => library(ui, m, d, look),
            },
            Some(Dest::Route(r)) => route_page(ui, m, d, look, r.clone()),
            Some(Dest::Downloads) => downloads_page(ui, m, d, look),
            Some(Dest::Equalizer) => settings::equalizer_page(ui, m, d, look),
            Some(Dest::Connect) => connect_page(ui, m, d, look),
            Some(Dest::PickPinned) => pick_pinned(ui, m, d, look),
        }
        ui.space(26.0);
    });
}

// ----- shared pieces -----


fn header(ui: &mut Ui, title: &str) {
    let w = ui.available_width();
    ui.space(4.0);
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Hover).rect;
    text_l(ui, 4.0, r.center().y, title, 27.0, Weight::Bold, Color::WHITE);
    ui.space(10.0);
}

pub(super) fn note(ui: &mut Ui, w: f32, s: &str) {
    let l = ui.layout_text(s, &TextStyle::new(13.5).weight(Weight::Regular).wrap(w));
    let r = ui.allocate_response(vec2(w, l.size.y + 6.0), Sense::Hover).rect;
    ui.painter().text(vec2(r.left() + 4.0, r.top()), &l, Color::white(0.6));
}

fn kind_label(k: LibraryKind) -> &'static str {
    match k {
        LibraryKind::LikedSongs => "Liked Songs",
        LibraryKind::YourEpisodes => "Your Episodes",
        LibraryKind::Playlist => "Playlist",
        LibraryKind::Artist => "Artist",
        LibraryKind::Album => "Album",
        LibraryKind::Show => "Podcast",
        LibraryKind::Audiobook => "Audiobook",
        LibraryKind::Episode => "Episode",
        LibraryKind::Folder => "Folder",
        LibraryKind::Other => "Saved",
    }
}

fn route_for(uri: &str, kind: LibraryKind) -> Route {
    if matches!(kind, LibraryKind::Folder) {
        if let Some(r) = Route::link(uri) {
            return r;
        }
    }
    Route::link(uri).unwrap_or_else(|| Route::item(uri))
}

fn open_uri(m: &mut Mobile, uri: &str) {
    m.pending_dest = Some(Dest::Route(Route::link(uri).unwrap_or_else(|| Route::item(uri))));
}

fn recent_track(it: &RecentItem) -> Track {
    Track {
        uri: it.uri.clone(),
        title: it.title.clone(),
        artist_names: strip_html(&it.subtitle),
        artists: it.artists.clone(),
        art: it.art.clone(),
        color: it.color,
        duration_ms: 0,
        playable: true,
        ..Default::default()
    }
}

fn press_row(ui: &mut Ui, r: Rect, held: bool) {
    if held {
        fill(ui, r, Corner::Radius(16.0), Color::white(0.08));
    }
}

/// A title with a smaller second line, followed by a chevron. Used for lists
/// of songs that are not part of a playable list.
fn item_row(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, art: &ImageSet, title: &str, sub: &str, song: u32, tag: Option<&str>) -> bool {
    let w = ui.available_width();
    let resp = ui.allocate_response(vec2(w, 58.0), Sense::Click);
    let r = resp.rect;
    press_row(ui, r, resp.held);
    let ar = rect(r.left() + 4.0, r.center().y - 22.0, 44.0, 44.0);
    d.cover(ui, ar, art, true, Icon::Music);
    stroke(ui, ar.shrink(0.6), Corner::Radius(22.0), 1.0, Color::white(0.18));
    let tx = ar.right() + 12.0;
    let room = (r.right() - 30.0 - tx).max(40.0);
    let chars = ((room / 7.8) as usize).max(6);
    text_l(ui, tx, r.center().y - 9.0, &fit(title, chars), 15.0, Weight::Semibold, Color::WHITE);
    if !sub.is_empty() {
        text_l(ui, tx, r.center().y + 9.0, &fit(sub, chars + 3), 12.0, Weight::Regular, Color::white(0.6));
    }
    if let Some(t) = tag {
        text_r(ui, r.right() - 26.0, r.center().y, t, 11.0, Weight::Semibold, Color::hex(song));
    }
    ui.painter().icon(vec2(r.right() - 12.0, r.center().y), 17.0, Icon::ChevronRight, Color::white(0.42));
    let _ = (m, d);
    resp.clicked()
}

/// One song row. Returns (tapped, like tapped).
fn track_row(ui: &mut Ui, d: &mut Desk, t: &Track, number: Option<usize>, active: bool, look: Look) -> (bool, bool) {
    let w = ui.available_width();
    let resp = ui.allocate_response(vec2(w, 60.0), Sense::Click);
    let r = resp.rect;
    if active {
        fill(ui, r, Corner::Radius(18.0), Color::white(0.10));
    } else {
        press_row(ui, r, resp.held);
    }
    let song = t.color.unwrap_or(0x7b5cff);
    match number {
        Some(n) => {
            if active {
                ui.painter().icon(vec2(r.left() + 16.0, r.center().y), 15.0, Icon::Play, Color::hex(GREEN));
            } else {
                text_cx(ui, r.left() + 16.0, r.center().y, &n.to_string(), 13.0, Weight::Medium, Color::white(0.5));
            }
            let ar = rect(r.left() + 32.0, r.center().y - 21.0, 42.0, 42.0);
            d.cover(ui, ar, &t.art, true, Icon::Music);
            stroke(ui, ar.shrink(0.6), Corner::Radius(21.0), 1.0, Color::white(0.18));
        }
        None => {
            let ar = rect(r.left() + 2.0, r.center().y - 22.0, 44.0, 44.0);
            d.cover(ui, ar, &t.art, true, Icon::Music);
            stroke(ui, ar.shrink(0.6), Corner::Radius(22.0), 1.0, Color::white(0.18));
        }
    }
    let tx = r.left() + 86.0;
    let room = (r.right() - 104.0 - tx).max(40.0);
    let chars = ((room / 7.8) as usize).max(6);
    let title = if t.title.is_empty() { "Unknown" } else { t.title.as_str() };
    let artist = if !t.artist_names.is_empty() {
        t.artist_names.clone()
    } else {
        t.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
    };
    let ink = if active { Color::hex(GREEN) } else { Color::WHITE };
    text_l(ui, tx, r.center().y - 9.0, &fit(title, chars), 14.5, Weight::Semibold, ink);
    if t.duration_ms > 0 {
        text_l(ui, tx, r.center().y + 9.0, &fit(&artist, chars + 3), 12.0, Weight::Regular, Color::white(0.6));
    } else {
        text_l(ui, tx, r.center().y + 9.0, &fit(&artist, chars + 3), 12.0, Weight::Regular, Color::white(0.6));
    }
    let dur = if t.duration_ms > 0 { mmss(t.duration_ms) } else { String::new() };
    text_r(ui, r.right() - 46.0, r.center().y, &dur, 11.5, Weight::Regular, Color::white(0.5));
    let liked = is_liked(d, &t.uri);
    let like_r = rect(r.right() - 42.0, r.center().y - 18.0, 36.0, 36.0);
    // The like button sits on top of the row: draw its glass after the row fill.
    let like = icon_button(ui, ui.make_id(("tr-like", &t.uri)), like_r, if liked { Icon::Heart } else { Icon::HeartOutline }, 17.0, liked, Some(song), look);
    (resp.clicked(), like)
}

fn cover_header(ui: &mut Ui, d: &mut Desk, art: &ImageSet, round: bool, title: &str, sub: &str, song: u32) {
    let w = ui.available_width();
    ui.space(6.0);
    let size = w.min(270.0);
    let r = ui.allocate_response(vec2(w, size + 14.0), Sense::Hover).rect;
    let ar = rect(r.center().x - size * 0.5, r.top(), size, size);
    glow(ui, ar, Corner::Radius(30.0), 40.0, Color::hex(song).alpha(0.45));
    d.cover(ui, ar, art, round, if round { Icon::User } else { Icon::Music });
    stroke(ui, ar.shrink(0.7), Corner::Radius(30.0), 1.2, Color::white(0.22));
    ui.space(8.0);
    let l = ui.layout_text(&fit(title, 34), &TextStyle::new(24.0).weight(Weight::Bold));
    let r = ui.allocate_response(vec2(w, l.size.y + 4.0), Sense::Hover).rect;
    ui.painter().text(vec2((r.center().x - l.size.x * 0.5).round(), r.top()), &l, Color::WHITE);
    if !sub.is_empty() {
        let l = ui.layout_text(&fit(sub, 60), &TextStyle::new(13.5).weight(Weight::Medium));
        let r = ui.allocate_response(vec2(w, l.size.y + 4.0), Sense::Hover).rect;
        ui.painter().text(vec2((r.center().x - l.size.x * 0.5).round(), r.top()), &l, Color::white(0.65));
    }
    ui.space(8.0);
}

/// Play, Shuffle and Download for a playlist or an album. Returns the pressed one.
fn action_pills(ui: &mut Ui, look: Look, song: u32, downloaded: bool) -> Option<u8> {
    let w = ui.available_width();
    let row = ui.allocate_response(vec2(w, 48.0), Sense::Hover).rect;
    let pw = (w - 16.0) / 3.0;
    let mut out = None;
    if pill_button(ui, ui.make_id("act-play"), rect(row.left(), row.top(), pw, 46.0), "Play", Some(Icon::Play), PillKind::Accent, None, look) {
        out = Some(0);
    }
    if pill_button(ui, ui.make_id("act-shuffle"), rect(row.left() + pw + 8.0, row.top(), pw, 46.0), "Shuffle", Some(Icon::Shuffle), PillKind::Glass, Some(song), look) {
        out = Some(1);
    }
    if pill_button(
        ui,
        ui.make_id("act-dl"),
        rect(row.left() + (pw + 8.0) * 2.0, row.top(), pw, 46.0),
        if downloaded { "Remove" } else { "Download" },
        Some(if downloaded { Icon::Trash } else { Icon::Download }),
        PillKind::Quiet,
        Some(song),
        look,
    ) {
        out = Some(2);
    }
    ui.space(8.0);
    out
}

fn tile(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, card: &Card, w: f32) -> bool {
    let resp = ui.allocate_response(vec2(w, w + 52.0), Sense::Click);
    let r = resp.rect;
    let ar = rect(r.left(), r.top(), w, w);
    d.cover(ui, ar, &card.art, card.round, if card.round { Icon::User } else { Icon::Music });
    stroke(ui, ar.shrink(0.6), Corner::Radius(20.0), 1.2, Color::white(0.2));
    if resp.held {
        fill(ui, ar, Corner::Radius(20.0), Color::white(0.12));
    }
    text_l(ui, r.left() + 2.0, r.top() + w + 15.0, &fit(&card.title, ((w / 7.2) as usize).max(6)), 13.5, Weight::Semibold, Color::WHITE);
    let sub = strip_html(&card.subtitle);
    if !sub.is_empty() {
        text_l(ui, r.left() + 2.0, r.top() + w + 33.0, &fit(&sub, ((w / 6.2) as usize).max(8)), 11.5, Weight::Regular, Color::white(0.6));
    }
    let _ = m;
    resp.clicked()
}

fn grid(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, cards: &[Card]) {
    let w = ui.available_width();
    let gap = 12.0;
    let cw = (w - gap) * 0.5;
    let mut open: Option<String> = None;
    for pair in cards.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing = gap;
            for c in pair {
                if tile(ui, m, d, c, cw) {
                    open = Some(c.uri.clone());
                }
            }
        });
    }
    if let Some(uri) = open {
        open_uri(m, &uri);
    }
}

fn shelf(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, title: &str, cards: &[Card], id: &'static str) {
    if cards.is_empty() {
        return;
    }
    let w = ui.available_width();
    ui.space(10.0);
    let h = ui.allocate_response(vec2(w, 26.0), Sense::Hover).rect;
    text_l(ui, 4.0, h.center().y, title, 18.0, Weight::Bold, Color::WHITE);
    ui.space(6.0);
    let tw = 128.0;
    let mut open: Option<String> = None;
    ScrollArea::horizontal().id(id).height(tw + 56.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing = 10.0;
            for c in cards {
                if tile(ui, m, d, c, tw) {
                    open = Some(c.uri.clone());
                }
            }
        });
    });
    if let Some(uri) = open {
        open_uri(m, &uri);
    }
}

// ----- Home -----

fn pinned_uri(d: &Desk) -> Option<String> {
    if let Some(u) = d.extra.pinned_playlist.as_ref().filter(|u| !u.is_empty()) {
        return Some(u.clone());
    }
    d.library()
        .iter()
        .find(|i| matches!(i.kind, LibraryKind::Playlist | LibraryKind::LikedSongs))
        .map(|i| i.uri.clone())
        .or_else(|| Some(LIKED.to_owned()))
}

/// The playlist the shortcut shows: the chosen one when it is in the library
/// or loaded, otherwise the first playlist, otherwise Liked Songs.
pub(super) fn pinned_target_pub(d: &Desk) -> (String, String) {
    pinned_target(d)
}

fn pinned_target(d: &Desk) -> (String, String) {
    if let Some(u) = d.extra.pinned_playlist.as_ref().filter(|u| !u.is_empty()) {
        if u == LIKED {
            return (u.clone(), "Liked Songs".to_owned());
        }
        if let Some(it) = d.library().iter().find(|i| &i.uri == u) {
            return (u.clone(), it.name.clone());
        }
        let r = Route::item(u);
        if let Some(Page::List(l)) = d.pages.get(&r).map(|p| p.as_ref()) {
            return (u.clone(), l.title.clone());
        }
        if let Some(Page::Album(a)) = d.pages.get(&r).map(|p| p.as_ref()) {
            return (u.clone(), a.title.clone());
        }
        return (u.clone(), "Pinned playlist".to_owned());
    }
    match pinned_uri(d) {
        Some(u) if u == LIKED => (u, "Liked Songs".to_owned()),
        Some(u) => {
            let name = d
                .library()
                .iter()
                .find(|i| i.uri == u)
                .map(|i| i.name.clone())
                .unwrap_or_else(|| "Pinned playlist".to_owned());
            (u, name)
        }
        None => (LIKED.to_owned(), "Liked Songs".to_owned()),
    }
}

fn home(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    let song = song_rgb(d);
    ui.space(6.0);
    let greeting = match d.pages.get(&Route::home()).map(|p| p.as_ref()) {
        Some(Page::Home(h)) if !h.greeting.is_empty() => h.greeting.clone(),
        _ => "Welcome back".to_owned(),
    };
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Hover).rect;
    text_l(ui, 4.0, r.center().y, &fit(&greeting, 24), 26.0, Weight::Bold, Color::WHITE);
    ui.space(8.0);

    // Search bar: a tap goes to the Search tab.
    let sb = ui.allocate_response(vec2(w, 48.0), Sense::Click);
    let sbr = sb.rect;
    let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(song).alpha(0.2)), 0.88);
    glass_at(ui, ui.make_id("home-search"), sbr, Corner::Capsule, mat, 1.0);
    stroke(ui, sbr.shrink(0.75), Corner::Capsule, 1.3, Color::white(0.34));
    ui.painter().icon(vec2(sbr.left() + 26.0, sbr.center().y), 20.0, Icon::Search, Color::white(0.72));
    text_l(ui, sbr.left() + 46.0, sbr.center().y, "What do you want to play?", 14.5, Weight::Medium, Color::white(0.62));
    if sb.clicked() {
        select_tab(ui.ctx, m, d, Tab::Search.index());
    }
    ui.space(14.0);

    // Four shortcut cards.
    let gap = 12.0;
    let cw = (w - gap) * 0.5;
    let ch = 82.0;
    let cards: [(&str, Icon, u32, Dest); 4] = [
        ("Liked Songs", Icon::Heart, 0x5b3df5, Dest::Route(Route::item(LIKED))),
        ("Recently played", Icon::Clock, 0x1f8f6a, Dest::Route(Route::Recents(0))),
        ("Local files", Icon::Folder, 0xb4562a, Dest::Route(Route::Files)),
        ("Downloads", Icon::Download, 0x1f6fa8, Dest::Downloads),
    ];
    let mut go: Option<Dest> = None;
    for pair in cards.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing = gap;
            for (label, icon, color, dest) in pair {
                let resp = ui.allocate_response(vec2(cw, ch), Sense::Click);
                let rr = resp.rect;
                let base = glass_mat(look, Material::REGULAR, Some(Color::hex(*color).alpha(0.5)), 0.86);
                glass_at(ui, ui.make_id(("home-card", *label)), rr, Corner::Radius(22.0), base, 1.0);
                if resp.held {
                    fill(ui, rr, Corner::Radius(22.0), Color::white(0.1));
                }
                stroke(ui, rr.shrink(0.7), Corner::Radius(21.5), 1.3, Color::white(0.36));
                let tile_r = rect(rr.left() + 10.0, rr.center().y - 22.0, 44.0, 44.0);
                grad(ui, tile_r, Corner::Radius(14.0), Color::hex(*color).alpha(0.95), Color::hex(*color).alpha(0.6), vec2(0., 1.));
                stroke(ui, tile_r.shrink(0.6), Corner::Radius(13.5), 1.0, Color::white(0.35));
                ui.painter().icon(tile_r.center(), 21.0, *icon, Color::WHITE);
                let tx = tile_r.right() + 10.0;
                let room = (rr.right() - 8.0 - tx).max(30.0);
                let max_chars = ((room / 7.4) as usize).max(5);
                let text = if *label == "Recently played" { "Recently played" } else { *label };
                text_l(ui, tx, rr.center().y, &fit(text, max_chars), 13.5, Weight::Semibold, Color::WHITE);
                if resp.clicked() {
                    go = Some(dest.clone());
                }
            }
        });
        ui.space(gap);
    }
    if let Some(dest) = go {
        m.pending_dest = Some(dest);
    }

    // Pinned playlist panel.
    ui.space(6.0);
    let (uri, name) = pinned_target(d);
    let route = Route::item(&uri);
    d.ensure(&route);
    let page = d.pages.get(&route).cloned();
    let err = d.errors.get(&route).copied();
    let loading = d.loading.contains_key(&route) || page.is_none();
    let (art, tracks) = match page.as_deref() {
        Some(Page::List(l)) => (l.art.clone(), l.tracks.clone()),
        Some(Page::Album(a)) => (a.art.clone(), a.tracks.clone()),
        _ => (ImageSet::default(), Vec::new()),
    };
    let shown_rows = tracks.len().min(3);
    let panel_h = 116.0 + 62.0 * (if tracks.is_empty() { 0 } else { shown_rows }) as f32 + 14.0;
    let panel_resp = ui.allocate_response(vec2(w, panel_h), Sense::Hover);
    let pr = panel_resp.rect;
    let tint = Color::hex(song).alpha(0.32);
    let mat = glass_mat(look, Material::REGULAR, Some(tint), 0.9);
    glass_at(ui, ui.make_id("pinned-panel"), pr, Corner::Radius(28.0), mat, 1.0);
    stroke(ui, pr.shrink(0.75), Corner::Radius(27.5), 1.3, Color::white(0.36));

    let art_r = rect(pr.left() + 14.0, pr.top() + 14.0, 88.0, 88.0);
    glow(ui, art_r, Corner::Radius(20.0), 16.0, Color::hex(song).alpha(0.35));
    d.cover(ui, art_r, &art, false, Icon::Music);
    stroke(ui, art_r.shrink(0.6), Corner::Radius(20.0), 1.1, Color::white(0.26));
    let tx = art_r.right() + 14.0;
    text_l(ui, tx, art_r.top() + 14.0, "PINNED PLAYLIST", 10.5, Weight::Semibold, Color::hex(GREEN));
    let name_room = ((pr.right() - 106.0 - tx) / 9.0) as usize;
    text_l(ui, tx, art_r.top() + 40.0, &fit(&name, name_room.max(6)), 20.0, Weight::Bold, Color::WHITE);
    let info = if tracks.is_empty() {
        if let Some(e) = err {
            friendly(e).to_owned()
        } else if loading {
            "Loading…".to_owned()
        } else {
            "No songs here yet.".to_owned()
        }
    } else {
        format!("{} songs · tap to play", tracks.len())
    };
    text_l(ui, tx, art_r.top() + 66.0, &fit(&info, (name_room + 8).max(10)), 12.5, Weight::Medium, Color::white(0.62));

    let change_r = rect(pr.right() - 96.0, pr.top() + 16.0, 82.0, 36.0);
    if pill_button(ui, ui.make_id("pinned-change"), change_r, "Change", None, PillKind::Glass, Some(song), look) {
        m.pending_dest = Some(Dest::PickPinned);
    }
    let open_r = rect(pr.left() + 6.0, pr.top() + 4.0, pr.width() - 108.0 - 6.0, 104.0);
    if ui.interact(ui.make_id("pinned-open"), open_r, Sense::Click).clicked() {
        m.pending_dest = Some(Dest::Route(route.clone()));
    }

    // Up to three tappable song rows.
    let mut play_i: Option<usize> = None;
    for i in 0..shown_rows {
        let t = &tracks[i];
        let rr = rect(pr.left() + 8.0, art_r.bottom() + 16.0 + i as f32 * 62.0, pr.width() - 16.0, 58.0);
        let resp = ui.interact(ui.make_id(("pinned-row", i)), rr, Sense::Click);
        if resp.held || resp.pressed {
            fill(ui, rr, Corner::Radius(18.0), Color::white(0.1));
        }
        let row_art = rect(rr.left() + 6.0, rr.center().y - 21.0, 42.0, 42.0);
        d.cover(ui, row_art, &t.art, true, Icon::Music);
        stroke(ui, row_art.shrink(0.6), Corner::Radius(21.0), 1.0, Color::white(0.2));
        let rtx = row_art.right() + 12.0;
        let chars = (((rr.right() - 60.0 - rtx) / 7.8) as usize).max(6);
        let title = if t.title.is_empty() { "Unknown" } else { t.title.as_str() };
        let artist = if !t.artist_names.is_empty() {
            t.artist_names.clone()
        } else {
            t.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
        };
        text_l(ui, rtx, rr.center().y - 9.0, &fit(title, chars), 14.5, Weight::Semibold, Color::WHITE);
        text_l(ui, rtx, rr.center().y + 9.0, &fit(&artist, chars + 3), 12.0, Weight::Regular, Color::white(0.6));
        if t.duration_ms > 0 {
            text_r(ui, rr.right() - 14.0, rr.center().y, &mmss(t.duration_ms), 11.5, Weight::Regular, Color::white(0.52));
        }
        ui.painter().icon(vec2(rr.right() - 26.0, rr.center().y), 0.0, Icon::Play, Color::WHITE);
        if resp.clicked() {
            play_i = Some(i);
        }
    }
    if let Some(i) = play_i {
        d.start(&name, &uri, &tracks, i);
    }
}

// ----- Search -----

fn search(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    let song = song_rgb(d);
    header(ui, "Search");

    // Search field.
    let sf = ui.allocate_response(vec2(w, 50.0), Sense::Hover).rect;
    let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(song).alpha(0.2)), 0.9);
    glass_at(ui, ui.make_id("search-glass"), sf, Corner::Capsule, mat, 1.0);
    stroke(ui, sf.shrink(0.75), Corner::Capsule, 1.3, Color::white(0.36));
    let inner = rect(sf.left() + 14.0, sf.top() + 7.0, sf.width() - 28.0, sf.height() - 14.0);
    let resp = ui.in_rect("search-edit", inner, |ui| {
        ui.add(TextEdit::new(&mut m.query).search().bare().hint("Songs, albums, artists…").width(inner.width()))
    });
    let q = m.query.trim().to_owned();
    let changed = resp.changed() || m.query != m.query_draft;
    m.query_draft = m.query.clone();
    let enter = resp.focused && ui.ctx.input.take_key(Key::Enter);
    let want_search = enter || (changed && m.search_active.is_some() && !q.is_empty());
    if (enter || resp.changed()) && q.is_empty() && m.search_active.is_some() && !enter {
        // Clearing the field returns to Last played.
        m.search_active = None;
        if matches!(d.route, Route::Search(_)) {
            d.route = Route::Search(String::new());
        }
    }
    if want_search {
        if let Some(r) = link_route(&q) {
            // A pasted link opens its page instead of searching for the text.
            m.search_active = None;
            m.query.clear();
            m.query_draft.clear();
            m.pending_dest = Some(Dest::Route(r));
            ui.ctx.set_focus(None);
        } else {
            m.search_active = Some(q.clone());
            d.extra.remember(&q);
            d.go(Route::Search(q.clone()));
            ui.ctx.set_focus(None);
        }
    }
    ui.space(10.0);

    if let Some(q) = m.search_active.clone().filter(|q| !q.is_empty()) {
        let route = Route::Search(q.clone());
        let page = d.pages.get(&route).cloned();
        let err = d.errors.get(&route).copied();
        match page.as_deref() {
            Some(Page::Search(s)) => search_results(ui, m, d, look, &route, s, &q),
            Some(Page::Browse(_)) => note(ui, w - 8.0, "Type something to search."),
            Some(_) => {}
            None => {
                if let Some(e) = err {
                    note(ui, w - 8.0, friendly(e));
                } else {
                    note(ui, w - 8.0, "Searching…");
                }
            }
        }
    } else {
        // Last played only: no recommendations, no genres, no categories.
        ui.space(6.0);
        let hr = ui.allocate_response(vec2(w, 28.0), Sense::Hover).rect;
        text_l(ui, 4.0, hr.center().y, "Last played", 18.0, Weight::Bold, Color::WHITE);
        ui.space(8.0);
        let played: Vec<RecentItem> = d.extra.played.iter().take(30).cloned().collect();
        if played.is_empty() {
            note(ui, w - 8.0, "Songs you play show up here.");
            return;
        }
        let mut play: Option<Track> = None;
        let mut open: Option<String> = None;
        for it in &played {
            let sub = strip_html(&it.subtitle);
            if item_row(ui, m, d, &it.art, &it.title, &sub, it.color.unwrap_or(song), None) {
                if it.kind == EntityKind::Track {
                    play = Some(recent_track(it));
                } else {
                    open = Some(it.uri.clone());
                }
            }
        }
        if let Some(t) = play {
            d.single(&t);
        }
        if let Some(uri) = open {
            open_uri(m, &uri);
        }
    }
}

fn group_scroll_id(group: SearchGroup) -> &'static str {
    match group {
        SearchGroup::Tracks => "srch-tracks",
        SearchGroup::Albums => "srch-albums",
        SearchGroup::Artists => "srch-artists",
        SearchGroup::Playlists => "srch-playlists",
        SearchGroup::Profiles => "srch-profiles",
        SearchGroup::Podcasts => "srch-podcasts",
        SearchGroup::Audiobooks => "srch-books",
        SearchGroup::Episodes => "srch-episodes",
        SearchGroup::Authors => "srch-authors",
    }
}

fn search_results(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, route: &Route, s: &SearchData, q: &str) {
    let w = ui.available_width();
    ui.space(4.0);
    if let Some(top) = &s.top {
        match top {
            TopResult::Track(t) => {
                let resp = ui.allocate_response(vec2(w, 74.0), Sense::Click);
                let r = resp.rect;
                let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(t.color.unwrap_or(0x7b5cff)).alpha(0.4)), 0.88);
                glass_at(ui, ui.make_id("srch-top"), r, Corner::Radius(24.0), mat, 1.0);
                stroke(ui, r.shrink(0.7), Corner::Radius(23.5), 1.2, Color::white(0.36));
                let ar = rect(r.left() + 12.0, r.center().y - 25.0, 50.0, 50.0);
                d.cover(ui, ar, &t.art, true, Icon::Music);
                text_l(ui, ar.right() + 12.0, r.center().y - 10.0, &fit(if t.title.is_empty() { "Unknown" } else { &t.title }, ((r.width() - 110.0) / 9.0) as usize), 17.5, Weight::Bold, Color::WHITE);
                text_l(ui, ar.right() + 12.0, r.center().y + 11.0, &fit(&t.artist_names, ((r.width() - 110.0) / 7.0) as usize), 12.5, Weight::Medium, Color::white(0.66));
                text_r(ui, r.right() - 14.0, r.center().y, "Play", 12.0, Weight::Semibold, Color::hex(GREEN));
                if resp.clicked() {
                    d.single(t);
                }
            }
            TopResult::Card(c) => {
                let resp = ui.allocate_response(vec2(w, 74.0), Sense::Click);
                let r = resp.rect;
                let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(c.color.unwrap_or(0x7b5cff)).alpha(0.4)), 0.88);
                glass_at(ui, ui.make_id("srch-top-card"), r, Corner::Radius(24.0), mat, 1.0);
                stroke(ui, r.shrink(0.7), Corner::Radius(23.5), 1.2, Color::white(0.36));
                let ar = rect(r.left() + 12.0, r.center().y - 25.0, 50.0, 50.0);
                d.cover(ui, ar, &c.art, c.round, if c.round { Icon::User } else { Icon::Music });
                text_l(ui, ar.right() + 12.0, r.center().y - 10.0, &fit(&c.title, ((r.width() - 110.0) / 9.0) as usize), 17.5, Weight::Bold, Color::WHITE);
                text_l(ui, ar.right() + 12.0, r.center().y + 11.0, &fit(&strip_html(&c.subtitle), ((r.width() - 110.0) / 7.0) as usize), 12.5, Weight::Medium, Color::white(0.66));
                ui.painter().icon(vec2(r.right() - 24.0, r.center().y), 18.0, Icon::ChevronRight, Color::white(0.5));
                if resp.clicked() {
                    open_uri(m, &c.uri);
                }
            }
        }
        ui.space(8.0);
    }

    if !s.tracks.is_empty() {
        let hr = ui.allocate_response(vec2(w, 28.0), Sense::Hover).rect;
        text_l(ui, 4.0, hr.center().y, "Songs", 18.0, Weight::Bold, Color::WHITE);
        ui.space(6.0);
        let active = d.audio.now_playing.as_ref().map(|t| t.uri.clone());
        let mut play_i: Option<usize> = None;
        let mut like_i: Option<usize> = None;
        for (i, t) in s.tracks.iter().enumerate() {
            let on = active.as_deref() == Some(t.uri.as_str());
            let (c, l) = track_row(ui, d, t, None, on, look);
            if c {
                play_i = Some(i);
            }
            if l {
                like_i = Some(i);
            }
        }
        if let Some(i) = like_i {
            d.like(ui.ctx, &s.tracks[i]);
        }
        if let Some(i) = play_i {
            let tracks = s.tracks.clone();
            d.start(q, "", &tracks, i);
        }
        show_more(ui, m, d, look, route, q, SearchGroup::Tracks, s);
    }

    card_group(ui, m, d, look, "Albums", &s.albums, SearchGroup::Albums, route, q, s);
    card_group(ui, m, d, look, "Artists", &s.artists, SearchGroup::Artists, route, q, s);
    card_group(ui, m, d, look, "Playlists", &s.playlists, SearchGroup::Playlists, route, q, s);
    card_group(ui, m, d, look, "Podcasts", &s.podcasts, SearchGroup::Podcasts, route, q, s);
    card_group(ui, m, d, look, "Episodes", &s.episodes, SearchGroup::Episodes, route, q, s);
    card_group(ui, m, d, look, "Audiobooks", &s.audiobooks, SearchGroup::Audiobooks, route, q, s);
    card_group(ui, m, d, look, "Authors", &s.authors, SearchGroup::Authors, route, q, s);
    card_group(ui, m, d, look, "Profiles", &s.profiles, SearchGroup::Profiles, route, q, s);
    if s.top.is_none() && s.tracks.is_empty() && s.albums.is_empty() && s.artists.is_empty() && s.playlists.is_empty() && s.podcasts.is_empty() && s.episodes.is_empty() {
        note(ui, w - 8.0, "No results. Try fewer words or a different spelling.");
    }
}

#[allow(clippy::too_many_arguments)]
fn card_group(
    ui: &mut Ui,
    m: &mut Mobile,
    d: &mut Desk,
    look: Look,
    title: &str,
    cards: &[Card],
    group: SearchGroup,
    route: &Route,
    q: &str,
    s: &SearchData,
) {
    if cards.is_empty() {
        return;
    }
    let w = ui.available_width();
    ui.space(12.0);
    let h = ui.allocate_response(vec2(w, 28.0), Sense::Hover).rect;
    text_l(ui, 4.0, h.center().y, title, 18.0, Weight::Bold, Color::WHITE);
    ui.space(6.0);
    let tw = 126.0;
    let mut open: Option<String> = None;
    ScrollArea::horizontal().id(group_scroll_id(group)).height(tw + 56.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing = 10.0;
            for c in cards {
                if tile(ui, m, d, c, tw) {
                    open = Some(c.uri.clone());
                }
            }
        });
    });
    if let Some(uri) = open {
        open_uri(m, &uri);
    }
    show_more(ui, m, d, look, route, q, group, s);
}

fn show_more(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, route: &Route, q: &str, group: SearchGroup, s: &SearchData) {
    let Some(&offset) = s.next.get(&group) else {
        return;
    };
    let _ = m;
    let w = ui.available_width();
    let loading = d.v.search_loading.contains(&(route.clone(), group));
    let slot = ui.allocate_response(vec2(w, 40.0), Sense::Hover).rect;
    if pill_button(ui, ui.make_id(("show-more", group as u8)), slot, if loading { "Loading…" } else { "Show more" }, None, PillKind::Quiet, None, look) {
        if d.v.search_loading.insert((route.clone(), group)) {
            d.jobs.search_more(route.clone(), q.to_owned(), group, offset);
        }
    }
    ui.space(4.0);
}

// ----- Library -----

fn lib_matches(kind: LibraryKind, filter: u8) -> bool {
    match filter {
        1 => matches!(kind, LibraryKind::Playlist | LibraryKind::LikedSongs),
        2 => matches!(kind, LibraryKind::Album),
        3 => matches!(kind, LibraryKind::Artist),
        4 => matches!(kind, LibraryKind::Show | LibraryKind::Audiobook | LibraryKind::Episode | LibraryKind::YourEpisodes),
        _ => true,
    }
}

fn library_rows(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, _look: Look, items: &[LibraryItem], filter: u8) {
    let w = ui.available_width();
    let song = song_rgb(d);
    let mut open: Option<Dest> = None;
    let mut shown = 0usize;
    for it in items.iter().filter(|i| lib_matches(i.kind, filter)) {
        shown += 1;
        let resp = ui.allocate_response(vec2(w, 66.0), Sense::Click);
        let r = resp.rect;
        press_row(ui, r, resp.held);
        let ar = rect(r.left() + 4.0, r.center().y - 25.0, 50.0, 50.0);
        d.cover(ui, ar, &it.art, true, if matches!(it.kind, LibraryKind::Artist) { Icon::User } else { Icon::Music });
        stroke(ui, ar.shrink(0.6), Corner::Radius(25.0), 1.0, Color::white(0.18));
        let tx = ar.right() + 12.0;
        let room = (r.right() - 34.0 - tx).max(40.0);
        let chars = ((room / 8.0) as usize).max(6);
        text_l(ui, tx, r.center().y - 9.0, &fit(&it.name, chars), 15.0, Weight::Semibold, Color::WHITE);
        let sub = if it.subtitle.is_empty() {
            kind_label(it.kind).to_owned()
        } else {
            format!("{} · {}", kind_label(it.kind), strip_html(&it.subtitle))
        };
        text_l(ui, tx, r.center().y + 9.0, &fit(&sub, chars + 4), 12.0, Weight::Regular, Color::white(0.6));
        if it.pinned {
            ui.painter().icon(vec2(r.right() - 22.0, r.center().y), 16.0, Icon::Pin, Color::hex(song));
        }
        if resp.clicked() {
            open = Some(Dest::Route(route_for(&it.uri, it.kind)));
        }
    }
    if shown == 0 {
        note(ui, w - 8.0, "Your library is empty here. Save songs and playlists to see them on this phone.");
    }
    if let Some(dest) = open {
        m.pending_dest = Some(dest);
    }
}

fn library(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let song = song_rgb(d);
    header(ui, "Your Library");
    let labels = ["All", "Playlists", "Albums", "Artists", "Podcasts"];
    if let Some(i) = chips(ui, look, song, "lib-filter", &labels, m.lib_filter as usize) {
        m.lib_filter = i as u8;
    }
    ui.space(8.0);
    let items: Vec<LibraryItem> = d.library().to_vec();
    library_rows(ui, m, d, look, &items, m.lib_filter);
}

// ----- loaded model pages -----

fn loading_note(ui: &mut Ui, d: &Desk, route: &Route) {
    let w = ui.available_width();
    if let Some(e) = d.errors.get(route) {
        note(ui, w - 8.0, friendly(e));
    } else {
        note(ui, w - 8.0, "Loading…");
    }
}

fn route_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, route: Route) {
    // Settings and Profile are phone pages, not worker pages.
    match &route {
        Route::Settings => {
            settings::settings_page(ui, m, d, look);
            return;
        }
        Route::Themes | Route::Theme(_) | Route::Profile => {
            d.ensure(&Route::Profile);
            if let Some(page) = d.pages.get(&Route::Profile).cloned() {
                if let Page::Profile(p) = page.as_ref() {
                    profile_view(ui, m, d, look, p);
                }
            } else {
                loading_note(ui, d, &Route::Profile);
            }
            return;
        }
        Route::Search(q) if q.is_empty() => {
            return;
        }
        _ => {}
    }
    if route != Route::Files && route != Route::Recents(0) && !matches!(route, Route::Profile) {
        d.ensure(&route);
    }
    let page = d.pages.get(&route).cloned();
    let Some(page) = page else {
        loading_note(ui, d, &route);
        return;
    };
    match page.as_ref() {
        Page::List(l) => playlist_view(ui, m, d, look, l),
        Page::Album(a) => album_view(ui, m, d, look, a),
        Page::Artist(a) => artist_view(ui, m, d, look, a),
        Page::Show(sp, tracks) => show_view(ui, m, d, look, sp, tracks),
        Page::Episode(ep) => episode_view(ui, m, d, look, ep),
        Page::Track(t) => track_view(ui, m, d, look, t),
        Page::Files(tracks) => files_view(ui, m, d, look, tracks),
        Page::Recent(rec) => recents_view(ui, m, d, look, rec),
        Page::User(u) => user_view(ui, m, d, look, u),
        Page::Profile(p) => profile_view(ui, m, d, look, p),
        Page::Library(lib) => {
            header(ui, "Your Library");
            library_rows(ui, m, d, look, &lib.items, 0);
        }
        Page::Search(s) => search_results(ui, m, d, look, &route, s, &s.query),
        Page::Genre(g) => {
            let song = g.color.unwrap_or(0x7b5cff);
            header(ui, &g.title);
            if !g.subtitle.is_empty() {
                note(ui, ui.available_width() - 8.0, &strip_html(&g.subtitle));
            }
            if !g.about.is_empty() {
                note(ui, ui.available_width() - 8.0, &strip_html(&g.about));
            }
            for (i, section) in g.sections.iter().enumerate() {
                let title = section.shelf.title.clone();
                let cards = section.shelf.cards.clone();
                if section.tiles.is_empty() {
                    let _ = song;
                    shelf(ui, m, d, &title, &cards, "genre-shelf");
                } else {
                    let w = ui.available_width();
                    ui.space(10.0);
                    let h = ui.allocate_response(vec2(w, 26.0), Sense::Hover).rect;
                    text_l(ui, 4.0, h.center().y, &fit(&title, 26), 18.0, Weight::Bold, Color::WHITE);
                    ui.space(6.0);
                    let gap = 10.0;
                    let cw = (w - gap) * 0.5;
                    let mut open: Option<String> = None;
                    for pair in section.tiles.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing = gap;
                            for t in pair {
                                let resp = ui.allocate_response(vec2(cw, 64.0), Sense::Click);
                                let rr = resp.rect;
                                let col = t.color;
                                let mat = glass_mat(look, Material::REGULAR, Some(Color::hex(col).alpha(0.5)), 0.86);
                                glass_at(ui, ui.make_id(("gtile", &t.uri)), rr, Corner::Radius(20.0), mat, 1.0);
                                stroke(ui, rr.shrink(0.7), Corner::Radius(19.5), 1.2, Color::white(0.34));
                                text_l(ui, rr.left() + 12.0, rr.center().y, &fit(&t.title, ((cw - 24.0) / 7.6) as usize), 13.5, Weight::Semibold, Color::WHITE);
                                if resp.clicked() {
                                    open = Some(t.uri.clone());
                                }
                            }
                        });
                        ui.space(gap);
                    }
                    if let Some(uri) = open {
                        open_uri(m, &uri);
                    }
                }
                let _ = i;
            }
            let _ = song;
        }
        Page::Cards(c) => {
            header(ui, if c.title.is_empty() { "Browse" } else { &c.title });
            if !c.subtitle.is_empty() {
                note(ui, ui.available_width() - 8.0, &strip_html(&c.subtitle));
            }
            ui.space(6.0);
            grid(ui, m, d, &c.cards);
        }
        Page::Records(a) => {
            header(ui, &a.name);
            shelf(ui, m, d, "Albums", &a.albums, "rec-albums");
            shelf(ui, m, d, "Singles and EPs", &a.singles, "rec-singles");
            shelf(ui, m, d, "Compilations", &a.compilations, "rec-comps");
        }
        Page::Home(h) => {
            // A home section opened from a link: show its shelves.
            for (i, section) in h.sections.iter().enumerate() {
                let title = if section.title.is_empty() { "For you" } else { section.title.as_str() };
                shelf(ui, m, d, title, &section.cards, "home-sec");
                let _ = i;
            }
        }
        Page::Browse(_) => {
            note(ui, ui.available_width() - 8.0, "Type something on the Search tab to search.");
        }
        Page::Lyrics(_) => {
            note(ui, ui.available_width() - 8.0, "Open a song and tap Lyrics in the player.");
        }
    }
}

fn profile_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, p: &actions::UserProfile) {
    let name = if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() };
    let sub = format!("@{}", p.username);
    ui.space(12.0);
    let w = ui.available_width();
    let size = 108.0;
    let r = ui.allocate_response(vec2(w, size + 8.0), Sense::Hover).rect;
    let ar = Rect::from_center_size(vec2(r.center().x, r.top() + size * 0.5), vec2(size, size));
    d.cover(ui, ar, &p.avatar, true, Icon::User);
    stroke(ui, ar.shrink(0.6), Corner::Capsule, 1.3, Color::white(0.3));
    ui.space(8.0);
    let l = ui.layout_text(&name, &TextStyle::new(24.0).weight(Weight::Bold));
    let r = ui.allocate_response(vec2(w, l.size.y + 4.0), Sense::Hover).rect;
    ui.painter().text(vec2((r.center().x - l.size.x * 0.5).round(), r.top()), &l, Color::WHITE);
    let l = ui.layout_text(&sub, &TextStyle::new(13.5).weight(Weight::Medium));
    let r = ui.allocate_response(vec2(w, l.size.y + 4.0), Sense::Hover).rect;
    ui.painter().text(vec2((r.center().x - l.size.x * 0.5).round(), r.top()), &l, Color::white(0.62));
    ui.space(16.0);
    let w = ui.available_width();
    let slot = ui.allocate_response(vec2(w, 50.0), Sense::Hover).rect;
    if pill_button(ui, ui.make_id("prof-settings"), slot, "Settings", Some(Icon::Gear), PillKind::Accent, None, look) {
        m.pending_dest = Some(Dest::Route(Route::Settings));
    }
    ui.space(10.0);
}

fn playlist_view(ui: &mut Ui, _m: &mut Mobile, d: &mut Desk, look: Look, l: &PlaylistPage) {
    let w = ui.available_width();
    let song = l.color.unwrap_or(0x7b5cff);
    let mut meta: Vec<String> = Vec::new();
    if !l.owner.is_empty() {
        meta.push(l.owner.clone());
    }
    let count = if l.total_tracks > 0 { l.total_tracks } else { l.tracks.len() as u64 };
    meta.push(format!("{count} songs"));
    if l.total_ms > 0 {
        meta.push(long_time(l.total_ms));
    }
    cover_header(ui, d, &l.art, false, &l.title, &meta.join(" · "), song);
    let uri = l.uri.clone();
    let title = l.title.clone();
    let tracks = l.tracks.clone();
    let downloaded = d.is_downloaded(&uri);
    let pressed = action_pills(ui, look, song, downloaded);
    if !l.description.trim().is_empty() {
        let desc = strip_html(&l.description);
        note(ui, w - 8.0, &fit(&desc, 260));
    }
    ui.space(6.0);
    match pressed {
        Some(0) => {
            if !tracks.is_empty() {
                d.start(&title, &uri, &tracks, 0);
            }
        }
        Some(1) => {
            if !tracks.is_empty() {
                d.set_shuffle_active(true);
                d.start(&title, &uri, &tracks, 0);
            }
        }
        Some(2) => {
            if downloaded {
                d.remove_download(ui.ctx, &uri);
            } else {
                d.start_download(ui.ctx, &uri);
            }
        }
        _ => {}
    }
    tracks_list(ui, d, look, &title, &uri, &tracks, true);
}

fn album_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, a: &AlbumPage) {
    let song = a.color.unwrap_or(0x7b5cff);
    let mut meta: Vec<String> = Vec::new();
    if !a.artist_names.is_empty() {
        meta.push(a.artist_names.clone());
    }
    if !a.year.is_empty() {
        meta.push(a.year.clone());
    }
    meta.push(format!("{} songs", a.tracks.len()));
    if a.total_ms > 0 {
        meta.push(long_time(a.total_ms));
    }
    cover_header(ui, d, &a.art, false, &a.title, &meta.join(" · "), song);
    let uri = a.uri.clone();
    let title = a.title.clone();
    let tracks = a.tracks.clone();
    let downloaded = d.is_downloaded(&uri);
    let pressed = action_pills(ui, look, song, downloaded);
    ui.space(4.0);
    match pressed {
        Some(0) => {
            if !tracks.is_empty() {
                d.start(&title, &uri, &tracks, 0);
            }
        }
        Some(1) => {
            if !tracks.is_empty() {
                d.set_shuffle_active(true);
                d.start(&title, &uri, &tracks, 0);
            }
        }
        Some(2) => {
            if downloaded {
                d.remove_download(ui.ctx, &uri);
            } else {
                d.start_download(ui.ctx, &uri);
            }
        }
        _ => {}
    }
    let _ = m;
    tracks_list(ui, d, look, &title, &uri, &tracks, true);
}

fn tracks_list(ui: &mut Ui, d: &mut Desk, look: Look, title: &str, uri: &str, tracks: &[Track], numbered: bool) {
    let w = ui.available_width();
    if tracks.is_empty() {
        if d.loading.contains_key(&Route::item(uri)) {
            note(ui, w - 8.0, "Loading songs…");
        } else {
            note(ui, w - 8.0, "No songs here yet.");
        }
        return;
    }
    let active = d.audio.now_playing.as_ref().map(|t| t.uri.clone());
    let mut play_i: Option<usize> = None;
    let mut like_i: Option<usize> = None;
    for (i, t) in tracks.iter().enumerate() {
        let on = active.as_deref() == Some(t.uri.as_str());
        let (c, l) = track_row(ui, d, t, if numbered { Some(i + 1) } else { None }, on, look);
        if c {
            play_i = Some(i);
        }
        if l {
            like_i = Some(i);
        }
    }
    if let Some(i) = like_i {
        d.like(ui.ctx, &tracks[i]);
    }
    if let Some(i) = play_i {
        d.start(title, uri, tracks, i);
    }
}

fn count(v: u64) -> String {
    if v >= 1_000_000 {
        format!("{:.1}M", v as f64 / 1_000_000.0)
    } else if v >= 1_000 {
        format!("{}k", v / 1_000)
    } else {
        v.to_string()
    }
}

fn artist_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, a: &ArtistPage) {
    let w = ui.available_width();
    let song = a.color.unwrap_or(0x7b5cff);
    let mut sub: Vec<String> = Vec::new();
    if a.monthly_listeners > 0 {
        sub.push(format!("{} monthly listeners", count(a.monthly_listeners)));
    } else if a.followers > 0 {
        sub.push(format!("{} followers", count(a.followers)));
    }
    cover_header(ui, d, &a.art, true, &a.name, &sub.join(" · "), song);
    let row = ui.allocate_response(vec2(w, 48.0), Sense::Hover).rect;
    let pw = (w - 8.0) * 0.5;
    let top = a.top_tracks.clone();
    let name = a.name.clone();
    let uri = a.uri.clone();
    if pill_button(ui, ui.make_id("ar-play"), rect(row.left(), row.top(), pw, 46.0), "Play", Some(Icon::Play), PillKind::Accent, None, look) {
        if !top.is_empty() {
            d.start(&name, &uri, &top, 0);
        }
    }
    if pill_button(ui, ui.make_id("ar-shuffle"), rect(row.left() + pw + 8.0, row.top(), pw, 46.0), "Shuffle", Some(Icon::Shuffle), PillKind::Glass, Some(song), look) {
        if !top.is_empty() {
            d.set_shuffle_active(true);
            d.start(&name, &uri, &top, 0);
        }
    }
    ui.space(10.0);
    if !a.bio.is_empty() {
        note(ui, w - 8.0, &fit(&strip_html(&a.bio), 240));
    }
    if !top.is_empty() {
        let hr = ui.allocate_response(vec2(w, 28.0), Sense::Hover).rect;
        text_l(ui, 4.0, hr.center().y, "Popular", 18.0, Weight::Bold, Color::WHITE);
        ui.space(6.0);
        tracks_list(ui, d, look, &name, &uri, &top, true);
    }
    shelf(ui, m, d, "Albums", &a.albums, "artist-albums");
    shelf(ui, m, d, "Singles and EPs", &a.singles, "artist-singles");
    shelf(ui, m, d, "Compilations", &a.compilations, "artist-comps");
    shelf(ui, m, d, "Featuring", &a.featuring, "artist-feat");
}

fn show_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, sp: &ShowPage, tracks: &[Track]) {
    let w = ui.available_width();
    let show = &sp.show;
    let song = show.color.unwrap_or(0x7b5cff);
    let mut sub: Vec<String> = Vec::new();
    if !show.publisher.is_empty() {
        sub.push(show.publisher.clone());
    }
    if sp.total_episodes > 0 {
        sub.push(format!("{} episodes", sp.total_episodes));
    }
    cover_header(ui, d, &show.art, false, &show.name, &sub.join(" · "), song);
    if !show.description.is_empty() {
        note(ui, w - 8.0, &fit(&strip_html(&show.description), 220));
        ui.space(6.0);
    }
    let uri = show.uri.clone();
    let name = show.name.clone();
    tracks_list(ui, d, look, &name, &uri, tracks, false);
    let _ = m;
}

fn episode_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, ep: &podcast::Episode) {
    let w = ui.available_width();
    let song = ep.color.unwrap_or(0x7b5cff);
    let mut sub: Vec<String> = Vec::new();
    if !ep.show_name.is_empty() {
        sub.push(ep.show_name.clone());
    }
    if !ep.release_date.is_empty() {
        sub.push(ep.release_date.clone());
    }
    if ep.duration_ms > 0 {
        sub.push(long_time(ep.duration_ms));
    }
    cover_header(ui, d, &ep.art, false, &ep.name, &sub.join(" · "), song);
    let row = ui.allocate_response(vec2(w, 48.0), Sense::Hover).rect;
    let track = ep.as_track();
    if pill_button(ui, ui.make_id("ep-play"), rect(row.left(), row.top(), w, 46.0), "Play episode", Some(Icon::Play), PillKind::Accent, None, look) {
        d.single(&track);
    }
    ui.space(10.0);
    if !ep.description.is_empty() {
        note(ui, w - 8.0, &fit(&strip_html(&ep.description), 600));
    }
    let _ = m;
}

fn track_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, t: &Track) {
    let w = ui.available_width();
    let song = t.color.unwrap_or(0x7b5cff);
    let title = if t.title.is_empty() { "Unknown".to_owned() } else { t.title.clone() };
    let sub = if !t.artist_names.is_empty() {
        t.artist_names.clone()
    } else {
        t.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")
    };
    cover_header(ui, d, &t.art, false, &title, &sub, song);
    let row = ui.allocate_response(vec2(w, 48.0), Sense::Hover).rect;
    if pill_button(ui, ui.make_id("trk-play"), rect(row.left(), row.top(), w, 46.0), "Play", Some(Icon::Play), PillKind::Accent, None, look) {
        d.single(t);
    }
    ui.space(8.0);
    shelf(ui, m, d, &format!("More by {}", sub), &[], "trk-more");
    let _ = m;
}

fn files_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look, tracks: &[Track]) {
    let w = ui.available_width();
    header(ui, "Local files");
    if tracks.is_empty() {
        note(ui, w - 8.0, "No local music was found on this phone.");
        return;
    }
    let active = d.audio.now_playing.as_ref().map(|t| t.uri.clone());
    let mut play_i: Option<usize> = None;
    for (i, t) in tracks.iter().enumerate() {
        let on = active.as_deref() == Some(t.uri.as_str());
        if track_row(ui, d, t, Some(i + 1), on, look).0 {
            play_i = Some(i);
        }
    }
    if let Some(i) = play_i {
        d.start("Local files", LOCAL, tracks, i);
    }
    let _ = m;
}

fn recents_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, _look: Look, rec: &RecentsPage) {
    let w = ui.available_width();
    header(ui, "Recently played");
    if rec.items.is_empty() {
        note(ui, w - 8.0, "Nothing played yet.");
        return;
    }
    let song = song_rgb(d);
    let mut play: Option<Track> = None;
    let mut open: Option<String> = None;
    for it in &rec.items {
        let sub = strip_html(&it.subtitle);
        if item_row(ui, m, d, &it.art, &it.title, &sub, it.color.unwrap_or(song), None) {
            if it.kind == EntityKind::Track {
                play = Some(recent_track(it));
            } else {
                open = Some(it.uri.clone());
            }
        }
    }
    if let Some(t) = play {
        d.single(&t);
    }
    if let Some(uri) = open {
        open_uri(m, &uri);
    }
}

fn user_view(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, _look: Look, u: &UserProfileView) {
    let w = ui.available_width();
    let name = if u.display_name.is_empty() { u.username.clone() } else { u.display_name.clone() };
    let song = u.color.unwrap_or(0x7b5cff);
    let mut sub: Vec<String> = vec![format!("@{}", u.username)];
    if u.followers > 0 {
        sub.push(format!("{} followers", count(u.followers)));
    }
    if u.following > 0 {
        sub.push(format!("{} following", count(u.following)));
    }
    cover_header(ui, d, &u.image, true, &name, &sub.join(" · "), song);
    if !u.bio.is_empty() {
        note(ui, w - 8.0, &fit(&strip_html(&u.bio), 220));
        ui.space(6.0);
    }
    shelf(ui, m, d, "Public playlists", &u.public_playlists, "user-pls");
    shelf(ui, m, d, "Top artists", &u.top_artists, "user-artists");
}

// ----- phone-only pages -----

fn downloads_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    header(ui, "Downloads");
    let song = song_rgb(d);
    let manifest = d.downloads.clone();
    let lib = manifest.library();
    if lib.items.is_empty() && manifest.standalone_tracks().is_empty() {
        note(ui, w - 8.0, "Nothing downloaded yet. Open a playlist and tap Download to keep it on this phone.");
        return;
    }
    for it in &lib.items {
        let resp = ui.allocate_response(vec2(w, 64.0), Sense::Click);
        let r = resp.rect;
        press_row(ui, r, resp.held);
        let ar = rect(r.left() + 4.0, r.center().y - 24.0, 48.0, 48.0);
        d.cover(ui, ar, &it.art, false, Icon::Music);
        stroke(ui, ar.shrink(0.6), Corner::Radius(13.0), 1.0, Color::white(0.2));
        let tx = ar.right() + 12.0;
        let chars = ((r.right() - 60.0 - tx) / 8.0).max(6.0) as usize;
        text_l(ui, tx, r.center().y - 9.0, &fit(&it.name, chars), 15.0, Weight::Semibold, Color::WHITE);
        text_l(ui, tx, r.center().y + 9.0, &format!("{} · {}", kind_label(it.kind), if it.count.is_some() { format!("{} songs", it.count.unwrap_or(0)) } else { "Downloaded".into() }), 12.0, Weight::Regular, Color::white(0.6));
        if resp.clicked() {
            m.pending_dest = Some(Dest::Route(Route::item(&it.uri)));
        }
    }
    let singles = manifest.standalone_tracks();
    if !singles.is_empty() {
        ui.space(10.0);
        let hr = ui.allocate_response(vec2(w, 28.0), Sense::Hover).rect;
        text_l(ui, 4.0, hr.center().y, "Songs", 18.0, Weight::Bold, Color::WHITE);
        ui.space(6.0);
        let active = d.audio.now_playing.as_ref().map(|t| t.uri.clone());
        let mut play_i: Option<usize> = None;
        let mut remove_i: Option<usize> = None;
        for (i, t) in singles.iter().enumerate() {
            let resp = ui.allocate_response(vec2(w, 58.0), Sense::Click);
            let r = resp.rect;
            press_row(ui, r, resp.held);
            let ar = rect(r.left() + 4.0, r.center().y - 21.0, 42.0, 42.0);
            d.cover(ui, ar, &t.art, true, Icon::Music);
            let tx = ar.right() + 12.0;
            let chars = ((r.right() - 60.0 - tx) / 7.8) as usize;
            let on = active.as_deref() == Some(t.uri.as_str());
            text_l(ui, tx, r.center().y - 9.0, &fit(if t.title.is_empty() { "Unknown" } else { &t.title }, chars.max(6)), 14.5, Weight::Semibold, if on { Color::hex(GREEN) } else { Color::WHITE });
            text_l(ui, tx, r.center().y + 9.0, &fit(&t.artist_names, chars.max(6) + 3), 12.0, Weight::Regular, Color::white(0.6));
            let rm_r = rect(r.right() - 42.0, r.center().y - 18.0, 36.0, 36.0);
            if icon_button(ui, ui.make_id(("dl-rm", &t.uri)), rm_r, Icon::Trash, 17.0, false, Some(song), look) {
                remove_i = Some(i);
            } else if resp.clicked() {
                play_i = Some(i);
            }
        }
        if let Some(i) = remove_i {
            d.remove_download(ui.ctx, &singles[i].uri);
        } else if let Some(i) = play_i {
            d.start("Downloads", "", &singles, i);
        }
    }
}

fn pick_pinned(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, _look: Look) {
    let w = ui.available_width();
    header(ui, "Pinned playlist");
    note(ui, w - 8.0, "Pick the playlist that the Home shortcut shows.");
    ui.space(8.0);
    let song = song_rgb(d);
    let current = pinned_uri(d);
    let mut chosen: Option<String> = None;
    let items: Vec<LibraryItem> = d
        .library()
        .iter()
        .filter(|i| matches!(i.kind, LibraryKind::Playlist | LibraryKind::LikedSongs))
        .cloned()
        .collect();
    for (i, it) in items.iter().enumerate() {
        let resp = ui.allocate_response(vec2(w, 64.0), Sense::Click);
        let r = resp.rect;
        press_row(ui, r, resp.held);
        let ar = rect(r.left() + 4.0, r.center().y - 24.0, 48.0, 48.0);
        d.cover(ui, ar, &it.art, false, Icon::Music);
        stroke(ui, ar.shrink(0.6), Corner::Radius(13.0), 1.0, Color::white(0.2));
        let tx = ar.right() + 12.0;
        let chars = ((r.right() - 52.0 - tx) / 8.0).max(6.0) as usize;
        text_l(ui, tx, r.center().y - 9.0, &fit(&it.name, chars), 15.0, Weight::Semibold, Color::WHITE);
        let sub = if it.subtitle.is_empty() { kind_label(it.kind).to_owned() } else { strip_html(&it.subtitle) };
        text_l(ui, tx, r.center().y + 9.0, &fit(&sub, chars + 4), 12.0, Weight::Regular, Color::white(0.6));
        let is_on = current.as_deref() == Some(it.uri.as_str());
        if is_on {
            ui.painter().icon(vec2(r.right() - 24.0, r.center().y), 19.0, Icon::Check, Color::hex(song));
        }
        if resp.clicked() {
            chosen = Some(it.uri.clone());
        }
        let _ = i;
    }
    if let Some(uri) = chosen {
        d.extra.pinned_playlist = Some(uri.clone());
        d.save();
        m.stack.retain(|x| !matches!(x, Dest::PickPinned));
        let _ = ui.ctx.toast(Some(Icon::Check), "Pinned playlist changed.");
    }
}

fn connect_page(ui: &mut Ui, m: &mut Mobile, d: &mut Desk, look: Look) {
    let w = ui.available_width();
    header(ui, "Spotify Connect");
    let song = song_rgb(d);
    let on = !d.extra.no_connect;
    if toggle_row(ui, look, "sync-connect", "Sync with other devices", "Play on speakers, computers and TVs in this account.", on) {
        d.sync_devices(!on);
    }
    ui.space(6.0);
    if !on {
        note(ui, w - 8.0, "Rustify plays on its own while other devices play something else. Turn sync on to see and control them.");
        return;
    }
    let snap = d.v.connect.clone();
    let mut line = if snap.connected { "Connected".to_owned() } else if snap.status.is_empty() { "Connecting…".to_owned() } else { snap.status.clone() };
    if !snap.connected {
        // Nothing more to show until the cluster arrives.
        note(ui, w - 8.0, &line);
        return;
    }
    if line == "Connected" {
        line = "Choose a device to move playback to.".to_owned();
    }
    note(ui, w - 8.0, &line);
    ui.space(6.0);
    let Some(cluster) = snap.cluster.clone() else {
        note(ui, w - 8.0, "Looking for devices…");
        return;
    };
    let active_id = cluster.active_device_id.clone();
    let local_id = snap.local_id.clone();
    let mut transfer: Option<(String, String)> = None;
    for dev in &cluster.devices {
        let resp = ui.allocate_response(vec2(w, 68.0), Sense::Click);
        let r = resp.rect;
        press_row(ui, r, resp.held);
        let is_active = dev.id == active_id || dev.is_active;
        let icon = if dev.is_self { Icon::Smartphone } else { Icon::Speaker };
        let badge = rect(r.left() + 8.0, r.center().y - 22.0, 44.0, 44.0);
        let on_c = if is_active { 1.0 } else { 0.0 };
        fill(ui, badge, Corner::Capsule, Color::white(0.10).lerp(Color::hex(GREEN), on_c * 0.9));
        ui.painter().icon(badge.center(), 22.0, icon, if is_active { Color::black(0.9) } else { Color::white(0.85) });
        let tx = badge.right() + 12.0;
        let chars = ((r.right() - 100.0 - tx) / 8.0).max(6.0) as usize;
        let name = d.extra.device_name(dev).to_owned();
        text_l(ui, tx, r.center().y - 9.0, &fit(&name, chars), 15.0, Weight::Semibold, if is_active { Color::hex(GREEN) } else { Color::WHITE });
        let sub = if is_active { "Playing now".to_owned() } else if dev.is_offline { "Offline".to_owned() } else if dev.is_self { "This phone".to_owned() } else { "Tap to move playback here".to_owned() };
        text_l(ui, tx, r.center().y + 9.0, &fit(&sub, chars + 4), 12.0, Weight::Regular, Color::white(0.6));
        if !is_active {
            ui.painter().icon(vec2(r.right() - 24.0, r.center().y), 18.0, Icon::ChevronRight, Color::white(0.45));
        }
        let ready = snap.connected && dev.can_play && !dev.is_offline && dev.can_transfer;
        if resp.clicked() && !is_active {
            if !ready {
                let _ = ui.ctx.toast(Some(Icon::Info), "This device can't receive playback.");
            } else if active_id.is_empty() {
                let _ = ui.ctx.toast(Some(Icon::Info), "There is no active playback to transfer.");
            } else {
                transfer = Some((active_id.clone(), dev.id.clone()));
            }
        }
    }
    if let Some((from, to)) = transfer {
        let paused = if from == local_id {
            !d.local.is_playing()
        } else {
            !cluster.player.is_active_playing()
        };
        d.connect_transfer(ui.ctx, &from, &to, paused);
        let _ = ui.ctx.toast(Some(Icon::Devices), "Moving playback…");
    }
    let _ = m;
    let _ = song;
}
