//! The icon of the app: on the window and in the tray.
use super::*;
use rust_glass::WindowIcon;
use std::cell::Cell;

/// The pictures in the icon file, the smallest first, with their sizes.
fn pictures() -> impl Iterator<Item = (u32, &'static [u8])> {
    let ico: &'static [u8] = include_bytes!("../../../assets/rustify.ico");
    let int = move |at: usize, bytes: usize| ico[at..at + bytes].iter().rev().fold(0, |n, b| n << 8 | *b as usize);
    (0..int(4, 2)).map(move |n| {
        let entry = 6 + n * 16;
        let from = int(entry + 12, 4);
        // 256 does not fit into the byte.
        ((ico[entry] as u32 + 255) % 256 + 1, &ico[from..from + int(entry + 8, 4)])
    })
}

/// The smallest picture with at least `size` pixels.
pub fn picture(size: u32) -> WindowIcon {
    let (_, png) = pictures().find(|p| p.0 >= size).or_else(|| pictures().last()).expect("pictures in the icon");
    let image = image::load_from_memory(png).expect("a picture in the icon").into_rgba8();
    WindowIcon { width: image.width(), height: image.height(), rgba: image.into_raw() }
}

/// Gives the window the icon, and again when the scale of the display changes.
pub fn follow(window: &Window) {
    type Shown = (rust_glass::winit::window::WindowId, u32);
    thread_local! {
        static SHOWN: Cell<Option<Shown>> = const { Cell::new(None) };
    }
    let now = (window.id(), (window.scale_factor() * 100.) as u32);
    if SHOWN.replace(Some(now)) != Some(now) {
        show(window)
    }
}

#[cfg(not(target_os = "macos"))]
fn window_icon(size: f64) -> Option<rust_glass::winit::window::Icon> {
    let p = picture(size.round() as u32);
    rust_glass::winit::window::Icon::from_rgba(p.rgba, p.width, p.height).ok()
}

#[cfg(windows)]
fn show(window: &Window) {
    use rust_glass::winit::platform::windows::WindowExtWindows;
    let scale = window.scale_factor();
    window.set_window_icon(window_icon(16. * scale));
    // The taskbar shows this one, in 24 points.
    window.set_taskbar_icon(window_icon(24. * scale));
}

/// X11 only. Wayland takes the icon of the desktop entry.
#[cfg(not(any(windows, target_os = "macos")))]
fn show(window: &Window) {
    window.set_window_icon(window_icon(64.))
}

#[cfg(target_os = "macos")]
fn show(_window: &Window) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_has_a_picture_for_every_size() {
        assert_eq!(pictures().map(|p| p.0).collect::<Vec<_>>(), [16, 20, 24, 32, 40, 48, 64, 128, 256]);
        for (wanted, got) in [(16, 16), (18, 20), (36, 40), (64, 64), (300, 256)] {
            let p = picture(wanted);
            assert_eq!((p.width, p.height, p.rgba.len()), (got, got, (got * got * 4) as usize));
            assert!(p.rgba[3] < 30 && p.rgba[((got / 2 * got + got / 2) * 4 + 3) as usize] == 255, "it has round corners");
        }
    }
}
