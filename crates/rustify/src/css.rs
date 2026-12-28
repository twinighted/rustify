//! The colors of the interface. Rustify has one theme, True Black: nothing but black and white,
//! for OLED screens and for people who want to see the covers and nothing else.
use rust_glass::prelude::*;

/// Panels of the interface, and the cards on them.
pub const PANEL: Color = Color::hex(0x121212);
pub const CARD: Color = Color::hex(0x282828);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CustomTheme {
    pub bg_top: Option<Color>,
    pub bg_bottom: Option<Color>,
    pub bg_glow: Option<Color>,

    pub accent: Option<Color>,
    pub text: Option<Color>,
    pub muted: Option<Color>,
    pub faint: Option<Color>,
    pub ink: Option<Color>,

    pub button_bg: Option<Color>,
    pub button_bg_bottom: Option<Color>,
    pub button_hover_bg: Option<Color>,
    pub button_color: Option<Color>,
    pub button_border: Option<Color>,
    pub button_opacity: Option<f32>,

    /// What the moods of the liked songs lie on.
    pub tag_bg: Option<Color>,
    pub button_active_bg: Option<Color>,
    pub button_active_bg_bottom: Option<Color>,
    pub button_active_color: Option<Color>,
    pub play_bg: Option<Color>,
    pub play_bg_bottom: Option<Color>,
    pub play_color: Option<Color>,

    pub icon_color: Option<Color>,
    pub icon_hover_bg: Option<Color>,

    /// What the panels are filled with. It follows from `surface_bg`.
    pub panel: Option<Color>,
    pub surface_bg: Option<Color>,
    pub surface_bg_bottom: Option<Color>,
    pub surface_border: Option<Color>,
    pub surface_opacity: Option<f32>,
    pub glass_tint: Option<f32>,
    pub glass_opacity: Option<f32>,
    pub blur: Option<f32>,

    pub radius: Option<f32>,
    pub button_radius: Option<f32>,
    pub cover_radius: Option<f32>,
    pub gap: Option<f32>,
    pub library_width: Option<f32>,
    pub row_height: Option<f32>,
    pub cover_size: Option<f32>,
    pub cover_space: Option<f32>,
}

impl CustomTheme {
    /// Colors of the Spotify desktop app, below those of True Black.
    fn spotify() -> Self {
        let gray = |hex| Some(Color::hex(hex));
        let (green, clear) = (Some(Color::hex(0x1ed760)), Some(Color::TRANSPARENT));
        Self {
            bg_top: gray(0),
            bg_bottom: gray(0),
            bg_glow: clear,
            accent: green,
            text: gray(0xffffff),
            muted: gray(0xb3b3b3),
            faint: gray(0x7c7c7c),
            ink: gray(0),
            button_bg: gray(0x2a2a2a),
            button_hover_bg: gray(0x3a3a3a),
            button_border: clear,
            button_active_bg: gray(0xffffff),
            button_active_color: gray(0),
            play_bg: green,
            play_color: gray(0),
            icon_hover_bg: clear,
            panel: Some(PANEL),
            surface_bg: Some(CARD),
            surface_border: clear,
            ..Default::default()
        }
    }
    /// These colors, and those of `base` where there are none.
    fn over(self, base: Self) -> Self {
        macro_rules! merge {
            ($($field:ident)*) => { Self { $($field: self.$field.or(base.$field)),* } };
        }
        merge!(bg_top bg_bottom bg_glow accent text muted faint ink
            button_bg button_bg_bottom button_hover_bg button_color button_border button_opacity
            button_active_bg button_active_bg_bottom button_active_color tag_bg play_bg play_bg_bottom play_color
            icon_color icon_hover_bg panel surface_bg surface_bg_bottom surface_border surface_opacity
            glass_tint glass_opacity blur radius button_radius cover_radius gap library_width row_height
            cover_size cover_space)
    }
}

/// `own` colors over those of the Spotify look.
fn resolve_in(own: CustomTheme) -> CustomTheme {
    let mut theme = own.over(CustomTheme::spotify());
    if let Some(color) = own.surface_bg {
        // The color is that of the panels. Cards on them stay as much apart from it as usual.
        let below = theme.bg_top.unwrap_or(Color::BLACK);
        let panel = below.lerp(Color { a: 1., ..color }, color.a);
        let light = 0.2126 * panel.r + 0.7152 * panel.g + 0.0722 * panel.b > 0.5;
        let card = panel.lerp(if light { Color::BLACK } else { Color::WHITE }, 0.055);
        (theme.panel, theme.surface_bg) = (Some(panel), Some(card));
        if own.surface_bg_bottom == own.surface_bg {
            theme.surface_bg_bottom = Some(card);
        }
        let side = |t: f32| Some(panel.lerp(if light { Color::BLACK } else { Color::WHITE }, t));
        theme.button_bg = own.button_bg.or(side(0.1));
        theme.button_hover_bg = own.button_hover_bg.or(side(0.17));
    }
    theme
}

fn true_black() -> CustomTheme {
    let white = Color::rgba(1., 1., 1., 1.);
    let black = Color::hex(0);
    let surface = Color::rgba(1., 1., 1., 0.07);
    resolve_in(CustomTheme {
        bg_top: Some(black),
        bg_bottom: Some(black),
        bg_glow: Some(Color::TRANSPARENT),
        glass_tint: Some(0.1),
        accent: Some(white),
        text: Some(Color::hex(0xf4f4f4)),
        muted: Some(Color::hex(0xa6a6a6)),
        faint: Some(Color::hex(0x7d7d7d)),
        ink: Some(black),
        surface_bg: Some(surface),
        surface_bg_bottom: Some(surface),
        surface_border: Some(Color::rgba(1., 1., 1., 0.1)),
        button_active_bg: Some(white),
        button_active_bg_bottom: Some(white),
        button_active_color: Some(black),
        play_bg: Some(white),
        play_bg_bottom: Some(white),
        play_color: Some(black),
        ..Default::default()
    })
}

thread_local! {
    static ACTIVE: CustomTheme = true_black();
}

/// The colors of True Black, and sizes as the layout's defaults have them.
pub fn active() -> CustomTheme {
    ACTIVE.with(|t| *t)
}

/// The interface has one look, the Spotify one.
pub fn spotify() -> bool {
    true
}

/// Nothing lies behind the window, so the panels are solid.
pub fn see_through() -> bool {
    false
}

pub fn apply_to_context(ctx: &mut Context, default_accent: Color) {
    let t = active();
    ctx.theme.accent = t.accent.unwrap_or(default_accent);
    ctx.theme.control_corner = Corner::Capsule;
    // Menus and dialogs go with the panels.
    if t.panel.is_some_and(|c| c != PANEL) && ctx.theme.flat.is_some() {
        ctx.theme.flat = t.surface_bg.map(|c| Color { a: 1., ..c }.lerp(Color::WHITE, 0.03))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn true_black_is_the_only_theme() {
        let t = active();
        assert_eq!(t.bg_top, Some(Color::hex(0)));
        assert_eq!(t.accent, Some(Color::hex(0xffffff)));
        assert_eq!(t.text, Some(Color::hex(0xf4f4f4)));
        assert_eq!(t.muted, Some(Color::hex(0xa6a6a6)));
        assert_eq!(t.play_bg, Some(Color::hex(0xffffff)));
        assert_eq!(t.play_color, Some(Color::hex(0)));
        assert_eq!(t.surface_bg_bottom, t.surface_bg);
        assert!(!see_through() && spotify());
    }
}
