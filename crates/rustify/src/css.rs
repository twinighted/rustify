//! The colors of the interface. Rustify has one theme, True Black: nothing but black and white,
//! for OLED screens and for people who want to see the covers and nothing else.
use rust_glass::prelude::*;
use std::sync::OnceLock;

/// Panels of the interface, and the cards on them.
pub const PANEL: Color = Color::hex(0x121212);
pub const CARD: Color = Color::hex(0x282828);

/// The colors of True Black, and sizes as the layout's defaults have them.
#[derive(Clone, Copy)]
pub struct Theme {
    pub bg_top: Option<Color>,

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

    pub panel: Option<Color>,
    pub surface_bg: Option<Color>,
    pub surface_bg_bottom: Option<Color>,
    pub surface_border: Option<Color>,
    pub surface_opacity: Option<f32>,

    pub radius: Option<f32>,
    pub gap: Option<f32>,
    pub library_width: Option<f32>,
    pub row_height: Option<f32>,
    pub cover_size: Option<f32>,
    pub cover_space: Option<f32>,
}

fn true_black() -> Theme {
    let white = Color::rgba(1., 1., 1., 1.);
    let black = Color::hex(0);
    let surface = Color::rgba(1., 1., 1., 0.07);
    // The color of the panels follows from the surface color; cards stay as far from them as usual.
    let panel = black.lerp(Color { a: 1., ..surface }, surface.a);
    let light = 0.2126 * panel.r + 0.7152 * panel.g + 0.0722 * panel.b > 0.5;
    let apart = if light { black } else { white };
    let card = panel.lerp(apart, 0.055);
    let side = |t: f32| panel.lerp(apart, t);
    Theme {
        bg_top: Some(black),
        accent: Some(white),
        text: Some(Color::hex(0xf4f4f4)),
        muted: Some(Color::hex(0xa6a6a6)),
        faint: Some(Color::hex(0x7d7d7d)),
        ink: Some(black),
        button_bg: Some(side(0.1)),
        button_bg_bottom: None,
        button_hover_bg: Some(side(0.17)),
        button_color: None,
        button_border: Some(Color::TRANSPARENT),
        button_opacity: None,
        tag_bg: None,
        button_active_bg: Some(white),
        button_active_bg_bottom: Some(white),
        button_active_color: Some(black),
        play_bg: Some(white),
        play_bg_bottom: Some(white),
        play_color: Some(black),
        icon_color: None,
        icon_hover_bg: Some(Color::TRANSPARENT),
        panel: Some(panel),
        surface_bg: Some(card),
        surface_bg_bottom: Some(card),
        surface_border: Some(Color::rgba(1., 1., 1., 0.1)),
        surface_opacity: None,
        radius: None,
        gap: None,
        library_width: None,
        row_height: None,
        cover_size: None,
        cover_space: None,
    }
}

pub fn active() -> &'static Theme {
    static ACTIVE: OnceLock<Theme> = OnceLock::new();
    ACTIVE.get_or_init(true_black)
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
    }
}
