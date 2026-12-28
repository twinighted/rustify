//! The picture that a color theme puts behind the whole window. It lies next to the theme's file, and
//! its place is `--bg-image: url("name.jpg")`. The panels become clear over it.
use super::*;
use rust_glass::paint::Painter;
use std::path::Path;

/// Larger ones are made smaller, which nobody sees behind a window.
const MOST: u32 = 2560;
const MOST_BYTES: u64 = 32 << 20;
/// How much black lies over a picture whose theme does not say it.
const VEIL: f32 = 0.55;

type Pixels = (u32, u32, Vec<u8>);
#[derive(Default)]
pub struct Picture {
    name: Option<&'static str>,
    coming: Option<mpsc::Receiver<Option<Pixels>>>,
    /// The picture, its width for its height, and when it came.
    here: Option<(ImageId, f32, f64)>,
}

/// Whether this can be the name of a picture next to the theme, and nothing elsewhere.
pub fn is_name(s: &str) -> bool {
    let plain = s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    let kind = s.rsplit_once('.').is_some_and(|(name, end)| !name.is_empty() && ["jpg", "jpeg", "png", "webp"].iter().any(|k| end.eq_ignore_ascii_case(k)));
    plain && kind && s.len() <= 80 && !s.starts_with('.')
}
fn read(path: &Path) -> Option<Pixels> {
    std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() <= MOST_BYTES)?;
    // A small file can still say it holds a huge picture. The limits keep the decode inside the
    // memory of a large photo, instead of letting it take as much as its header asks for.
    let mut reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let image = if image.width().max(image.height()) > MOST { image.resize(MOST, MOST, image::imageops::FilterType::Triangle) } else { image };
    let image = image.into_rgba8();
    Some((image.width(), image.height(), image.into_raw()))
}
/// The part of a picture that fills `a` without changing its shape.
fn cover(aspect: f32, a: Rect) -> Rect {
    let k = a.width() / a.height().max(1.) / aspect.max(0.01);
    let (w, h) = if k < 1. { (k, 1.) } else { (1., 1. / k) };
    rect((1. - w) * 0.5, (1. - h) * 0.5, w, h)
}

impl Desk {
    /// Draws the picture of the theme over the whole window, if it has one.
    pub fn theme_picture(&mut self, ctx: &mut Context) {
        let name = css::active().bg_image;
        let p = &mut self.picture;
        if p.name != name {
            p.name = name;
            if let Some((old, ..)) = p.here.take() {
                ctx.remove_image(old)
            }
            css::set_picture_missing(false);
            p.coming = name.map(|name| {
                let (tx, rx) = mpsc::channel();
                let path = themes::folder().join(name);
                std::thread::spawn(move || {
                    // The window is not polled while the picture is read. When it is ready,
                    // this wake makes the next frame take it, unless nobody wants it any more.
                    if tx.send(read(&path)).is_ok() {
                        crate::tray::wake()
                    }
                });
                rx
            });
        }
        if let Some(rx) = &p.coming {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                Ok(Some((w, h, pixels))) => {
                    p.here = Some((ctx.add_image(w, h, pixels), w as f32 / h as f32, ctx.time));
                    p.coming = None
                }
                _ => {
                    // Without it the panels are as solid as always.
                    css::set_picture_missing(true);
                    p.coming = None;
                    ctx.request_repaint()
                }
            }
        }
        let Some((id, aspect, since)) = p.here else { return };
        let t = if ctx.theme.reduce_motion { 1. } else { ((ctx.time - since) * 3.).clamp(0., 1.) as f32 };
        if t < 1. {
            ctx.request_repaint()
        }
        let s = ctx.screen;
        let veil = css::active().bg_overlay_opacity.unwrap_or(VEIL);
        let mut p = ctx.background();
        p.image(s, 0., id, cover(aspect, s), Color::white(t));
        p.fill(s, 0., Color::black(veil * t))
    }
}

impl Picture {
    /// Lets go of the picture while the window is hidden or covered; the next frame loads it
    /// again. A full-window picture is tens of megabytes, too much to keep out of sight.
    pub fn rest(&mut self, ctx: &mut Context) {
        if let Some((id, ..)) = self.here.take() {
            ctx.remove_image(id)
        }
        self.name = None;
        self.coming = None;
    }
}

/// The light line around what lies on the picture.
pub fn rim(p: &mut Painter<'_>, a: Rect, corner: impl Into<Corner>) {
    if css::see_through() {
        p.stroke(a, corner, 1., css::active().surface_border.unwrap_or(Color::white(0.2)))
    }
}
#[test]
fn a_picture_fills_the_window_in_its_own_shape() {
    let wide = cover(2., rect(0., 0., 100., 100.));
    assert_eq!((wide.width(), wide.height(), wide.left()), (0.5, 1., 0.25));
    let tall = cover(0.5, rect(0., 0., 100., 100.));
    assert_eq!((tall.width(), tall.height(), tall.top()), (1., 0.5, 0.25));
}
#[test]
fn a_picture_lies_next_to_its_theme() {
    for good in ["2b.jpg", "my-wall_2.PNG", "a.webp"] {
        assert!(is_name(good), "{good}")
    }
    for bad in ["", ".jpg", "../a.jpg", "a/b.jpg", "c:\\a.jpg", "https://x.org/a.jpg", "a.svg", "session.json"] {
        assert!(!is_name(bad), "{bad}")
    }
}
#[test]
fn a_theme_with_a_picture_is_see_through() {
    let read = |css: &str| css::parse_css_with_stats(css).0;
    let t = read(":root { --bg-image: url(\"wall.jpg\"); --surface-bg: rgba(255, 255, 255, 0.02) }");
    assert_eq!(t.bg_image, Some("wall.jpg"));
    assert_eq!(read(":root { --bg-image: url(\"https://x.org/wall.jpg\") }").bg_image, None);
    let shown = css::resolve_in(t);
    assert!(shown.panel.unwrap().a < 0.1 && shown.surface_bg.unwrap().a < 0.2);
    let solid = css::resolve_in(css::CustomTheme { bg_image: None, ..t });
    assert!(solid.panel.unwrap().a > 0.99, "without one the panels stay as they were");
}
