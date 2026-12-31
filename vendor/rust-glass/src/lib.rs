//! A GPU rendered UI framework in the style of Apple's Liquid Glass, with an
//! immediate mode API.
//!
//! You describe the whole interface every frame in [`App::update`]. Widgets
//! return a [`Response`] that tells you whether they were clicked or changed.
//! Glass controls bend, blur and tint whatever is drawn behind them,
//! including other glass.
//!
//! ```no_run
//! use rust_glass::prelude::*;
//!
//! struct Hello {
//!     volume: f32,
//! }
//!
//! impl App for Hello {
//!     fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
//!         let area = ctx.screen.shrink(24.0);
//!         region(ctx, "main", area, |ui| {
//!             ui.heading("Hello");
//!             ui.slider(&mut self.volume, 0.0..=1.0);
//!             if ui.prominent_button("Reset").clicked() {
//!                 self.volume = 0.5;
//!             }
//!         });
//!     }
//! }
//!
//! fn main() -> Result<(), String> {
//!     run(Options::default(), Hello { volume: 0.3 })
//! }
//! ```
//!
//! The [`guide`] explains layout, widgets, theming, materials and testing.

#![warn(missing_docs)]

#[cfg(target_os = "android")]
mod android;
pub mod accessibility;
pub mod animation;
pub mod app;
mod clipboard;
pub mod color;
pub mod context;
pub mod geometry;
pub(crate) mod gpu;
pub mod headless;
pub mod icon;
pub mod input;
pub mod material;
pub mod paint;
mod raster;
pub mod text;
pub mod theme;
pub mod ui;
pub mod widgets;

/// How to build an app with rust-glass, with examples for every part of the
/// API.
#[doc = include_str!("../GUIDE.md")]
pub mod guide {}

pub use app::{App, FrameInfo, FrameStats, FrameTimes, GraphicsNote, Options, Quality, WindowIcon};
#[cfg(not(target_os = "android"))]
pub use app::run;
#[cfg(target_os = "android")]
pub use app::run_android;
pub use color::Color;
pub use context::{Context, Id, Insets, Order, Response, Sense, Waker};
pub use geometry::{Rect, Vec2, rect, vec2};
pub use gpu::SplashScene;
pub use icon::Icon;
pub use material::{Corner, Glass, GlassShape, Material};
pub use paint::{ImageId, Painter};
pub use theme::{Surface, Theme};
pub use ui::{Ui, Widget};
/// The windowing library rust-glass runs on, for [`App::window_created`].
pub use winit;

/// Sets the wave mask of the splash logo: coverage values, one byte per pixel,
/// row by row. Call it before the first window is created. Kept static because
/// the shader uploads it once with the renderer.
pub fn set_splash_mask(bytes: &'static [u8], width: u32, height: u32) {
    gpu::set_splash_mask(bytes, width, height);
}

/// True while the app is in front of the user. Always true off Android.
/// On Android it follows `onResume`/`onPause` of the activity, so animations,
/// repaints and game-like effects stop when the app is hidden or the screen is off.
pub fn is_foreground() -> bool {
    #[cfg(target_os = "android")]
    {
        android::android_foreground()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

/// Sends the activity to the background. No-op off Android. The mobile shell
/// calls it when Back is pressed on the home screen.
pub fn move_to_back() {
    #[cfg(target_os = "android")]
    android::android_move_to_back();
}

/// Takes the link or text another app asked Rustify to open, if any.
/// `spotify:...`, `https://open.spotify.com/...` and plain text are handed
/// over as received.
pub fn take_uri() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        android::android_take_uri()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Tells the Android bridge where the app's private files live and where to
/// write its startup crumbs. Called once from `android_main`.
#[cfg(target_os = "android")]
pub fn set_android_data_dir(dir: std::path::PathBuf) {
    android::android_set_data_dir(dir);
}

/// Tells the Android bridge where the shared `Android/data/<package>/files`
/// folder is, so the crash log gets a copy the listener can open.
#[cfg(target_os = "android")]
pub fn set_android_external_dir(dir: std::path::PathBuf) {
    android::android_set_external_dir(dir);
}

/// Starts the millisecond clock used in Android crumbs. Called once from
/// `android_main` before the first crumb.
#[cfg(target_os = "android")]
pub fn mark_android_start() {
    android::android_mark_start();
}

/// Wakes the Android host loop from another thread, for example when a media
/// button on the notification was pressed.
#[cfg(target_os = "android")]
pub fn wake_android_host() {
    android::wake_host_from_java();
}

/// Blocks after a fatal Android error until the user closes the error screen or
/// the activity is destroyed (or `timeout` runs out).
#[cfg(target_os = "android")]
pub fn wait_for_android_exit(timeout: std::time::Duration) {
    android::wait_for_exit(timeout);
}

/// Appends a startup crumb to `files/last-crash.txt` on Android, so a crash
/// or a hang shows how far the app got. No-op elsewhere.
pub fn crumb(text: &str) {
    #[cfg(target_os = "android")]
    android::android_crumb(text);
    #[cfg(not(target_os = "android"))]
    let _ = text;
}

/// Shows the English error screen with a Share report button on Android.
/// Elsewhere the message goes to the log.
pub fn show_error(message: &str) {
    log::error!("{message}");
    #[cfg(target_os = "android")]
    android::android_show_error(message);
}

/// Shows a short system toast on Android. Elsewhere it is logged.
pub fn toast(message: &str) {
    #[cfg(target_os = "android")]
    android::android_toast(message);
    #[cfg(not(target_os = "android"))]
    log::debug!("{message}");
}

/// Everything an app usually needs: `use rust_glass::prelude::*;`
pub mod prelude {
    pub use crate::animation::{Spring, Tuning};
    pub use crate::text::{TextAlign, TextStyle, Weight};
    pub use crate::ui::Align;
    pub use crate::widgets::button::{Button, ButtonGroup, ButtonKind, ButtonSize, SplitButton};
    pub use crate::widgets::checkbox::{Checkbox, Radio};
    pub use crate::widgets::collapsing::Collapsing;
    pub use crate::widgets::color_picker::ColorPicker;
    pub use crate::widgets::dialog::{alert, modal, sheet};
    pub use crate::widgets::image::Image;
    pub use crate::widgets::list::{SettingsRow, nav_list, section, table};
    pub use crate::widgets::menu::{ComboBox, MenuButton, MenuItem, context_menu};
    pub use crate::widgets::panel::{Panel, region};
    pub use crate::widgets::popup::{PopupFrom, popup, popup_cover, popup_shown, tooltip};
    pub use crate::widgets::progress::{Gauge, ProgressBar, Spinner};
    pub use crate::widgets::scroll::ScrollArea;
    pub use crate::widgets::segmented::Segmented;
    pub use crate::widgets::slider::{DragValue, Slider, Stepper};
    pub use crate::widgets::tab_bar::TabBar;
    pub use crate::widgets::text_edit::TextEdit;
    pub use crate::widgets::toggle::Toggle;
    pub use crate::widgets::window::Window;
    pub use crate::{
        App, Color, Context, Corner, FrameInfo, Glass, GlassShape, Icon, Id, ImageId, Material, Options,
        Order, Quality, Rect, Response, Sense, Surface, Theme, Ui, Vec2, Widget, rect, vec2,
    };
}
