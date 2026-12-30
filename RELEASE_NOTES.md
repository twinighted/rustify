# Rustify 0.2.5

Android release for Rustify Mobile: a new launcher icon, a splash logo that fits the screen, and a startup that shows the reason when something fails instead of closing.

## What’s new

- **Launcher icon:** the home screen icon is now the green Spotify logo: the #1ED760 circle with the three black waves, edge to edge inside the adaptive icon tile. A matching monochrome layer covers themed icons, and PNG icons at every density cover launchers that ask for a plain bitmap.
- **Splash:** the logo is sized from the screen width (30% of the width, 36% at the peak of the pop), so the whole circle fits with a margin on tall phones such as 1280x2772. The idea 18 animation is kept.
- **Startup report:** Rustify writes every startup step to `files/last-crash.txt`: activity create, library load, JNI attach, native init, event loop, window and graphics, insets, first frame. A Rust panic no longer closes the app: the window stays and the report shows the reason.
- **Error screen:** if the window or the native code cannot start, Rustify shows a full screen report with the reason and a Close button instead of closing. A 15 second watchdog shows the last reached step if the first frame never comes.
- **Stable calls into Android:** native calls into the app now find the app's own classes through the activity's class loader, so notifications, media controls and the splash exit work on every Android version.

## Downloads

| Platform | Files |
| --- | --- |
| Android arm64-v8a (Android 8+) | `Rustify-Mobile-0.2.5-arm64.apk` |

# Rustify 0.2.4

Android release for Rustify Mobile: the new phone look, the liquid glass tab bar, the sleep timer and the new splash.

## What’s new

- **New phone look:** every screen takes the colours of the playing song from its album art, and stays pure AMOLED black until a song plays. The player is full bleed: the cover runs edge to edge, the title and artist sit over the lower art in Fredoka One, and a slim white progress bar sits above clean controls.
- **Liquid glass tab bar:** Home, Search, Library, Album, Queue and Settings share one clear glass strip with a sliding glass bubble, a soft white glow and an outline ring that breathes in the song colour while music plays. Every song row and shortcut card has a glass play button with a white rim and glow.
- **New screens and splash:** Home shows a 2x2 shortcut grid and the pinned playlist with three songs, Search shows the last played songs, and Settings groups the look, glass bar, performance and audio switches. The start animation can run at up to 120 Hz and compiles its shader before the first frame.

## Android

- **Glass bar:** hold and drag on the tab strip to move the bubble; a glass glow and light bend follow the finger. At rest the bar runs no timer and does not repaint.
- **Sleep timer:** 15, 30, 45 or 60 minutes from Queue or Settings. It never arms while playback is paused.
- **Audio:** post gain and limiter on the phone Settings screen, the limiter also sets loudness levelling; the crossfade switch is stored with the other settings.
- **Splash:** the GPU shader splash switch skips the shader and uses the vector backdrop. High performance mode lets the splash run at the fastest mode of the display.

## Downloads

| Platform | Files |
| --- | --- |
| Android arm64-v8a (Android 8+) | `Rustify-Mobile-0.2.4-arm64.apk` |

# Rustify 0.2.3

Android release for Rustify Mobile: the start crash is fixed, the launcher icon and the start animation are new, and the app is tuned for the phone.

## What’s new

- **Start crash fixed:** the native library is now loaded through the app class loader, so the insets, back, link and media callbacks resolve on every start; a missing callback can no longer stop the UI.
- **New launcher icon:** the adaptive icon fills the whole tile with the #1ED760 green circle and the black waves, like the real Spotify app icon.
- **New start animation:** on a fresh start, green notes and pink leaves orbit and merge into the Spotify mark, then rings and particles burst over a swirling light scene; returning from the background skips it.

## Android

- Targets Android 16 (API 36): standard edge-to-edge insets, the predictive back dispatcher and 16 KB page alignment for the HyperOS 4 update.
- Built for arm64-v8a with Cortex-A78 code generation for the Snapdragon 6s Gen 4.
- While a song plays, the media notification is refreshed every 15 seconds instead of every second; a real seek still shows at once. Hidden, the renderer waits for events instead of ticking; paused, it draws no frame while nothing animates.

## Downloads

| Platform | Files |
| --- | --- |
| Android arm64-v8a (Android 8+) | `Rustify-Mobile-0.2.3-arm64.apk` |

# Rustify 0.2.2

The biggest update since 0.2.1: a third interface, Listening Activity, themes as whole looks, and many playback, desktop and speed improvements.

## What’s new

- **Apple Music:** A third look with its own sidebar and pages, a big player with lyrics and queue, light and dark appearance, and an animated previews feed.
- **Listening Activity:** See what the people you follow are playing on Spotify in a panel next to the page, with a button beside your picture; it updates only while the panel is open in the active window.
- **Themes as whole looks:** Spotify, Liquid Glass and Apple Music are written in Rust, and every theme keeps its own settings, color theme and element colors; color themes and Custom CSS remain yours to edit and share.

## Interface and themes

- Every theme has its own settings on the **Appearance** tab: corners, sizes, glass, refraction, edge highlights, cover color and the options of each version. **Reset theme settings** puts them back.
- **Colors** keeps a color theme for each theme separately, and element colors belong to the theme in use. A color theme can put a picture behind the window, and **Synthwave 84** joins the gallery.
- **Themes** now shows refreshed pictures of every version and its settings.
- Spotify version: window buttons moved into the top bar with the search, and track tables keep their columns readable in narrower windows.
- Every action in a menu has its own icon.
- Liked Songs and Your Episodes stay in the library list.
- Long translations and every script get the room and fonts they need; settings search, menus and dialogs are tidier.
- Playlists, albums and artists can be dragged into Your Library, and the right panel in Liquid Glass can be resized.

## Playback

- Songs can play at another tempo while keeping their own key, and each song can also be transposed by up to 12 semitones.
- All songs play as loud as in Spotify’s desktop app, with the levels Loud, Normal and Quiet and a slider curve that matches Spotify.
- Smart Shuffle mixes similar songs into the shuffled queue, with a switch of its own.
- Mix works on album pages too, and transitions continue into the songs autoplay adds.
- A track that is unavailable or gone no longer starts a different or skipped song.
- Tracks start sooner without sending more requests to Spotify: allowed formats are remembered per account, missing relinks are cached, and audio files are requested while the relink is looked up. Fewer repeated 403 replies and a faster first track.
- Audio tags, local files, damaged files, Ogg export, Canvas and downloads received fixes from QA reports.
- Connect no longer floods Spotify when the volume changes on another device, and download exports stop after signing out or changing the proxy.

## Desktop

- **Windows:** the taskbar preview now names the playing song and artist, and has the plus-in-a-circle **Add to Liked Songs** button beside previous, play and next. It turns into a check once the track is liked and is hidden when there is nothing to like.
- **Windows:** media controls get their covers through the proxy, and the taskbar preview buttons work in every version.
- **macOS:** Liquid Glass gets its translucent sidebar back without losing frames, lighter window frames, its own app icon and artwork in Now Playing.
- **Linux:** packaging and the Flatpak/Snap metadata stay in sync with the version; Flatpak, Snap, AUR and Nix builds come from the same release.
- Release builds use thin LTO and one codegen unit, so the app is smaller and audio decoding faster.
- MPRIS and lyrics continue updating while another window covers Rustify.
- Scrolling, playing bars, drawers and transitions use fewer frames and less memory, including on integrated graphics.
- Discord Rich Presence shows the new logo.

## Thanks

To everyone whose code is in this version: @aldinal21, @ejatapibeda, @FlaZaY29, @Glongq, @holymode, @InferTop4ik, @JCicconi-31, @ludovicthenot, @NotBoru, @nytrek, @TryCoffee and everyone who reported bugs and shared themes.

## Updating

Choose **Update Now** when prompted or open **Settings → Check for updates**. This works from 0.2.1 and earlier releases with the built-in updater.

## Downloads

| Platform | Files |
| --- | --- |
| Windows x64 | `Rustify-0.2.2-windows-x86_64-Setup.exe` (installer) or `Rustify-0.2.2-windows-x86_64.exe` (portable) |
| macOS 12+ (Apple Silicon and Intel) | `Rustify-0.2.2-macos-universal.dmg` or `.zip` |
| Linux x86_64 (glibc 2.39+) | `.deb`, `.rpm`, Arch `.pkg.tar.zst`, AppImage, Flatpak, Snap, `.tar.gz`, or the standalone binary |
| NixOS / Nix | `nix run github:Davidonchik/rustify` or `nix profile install github:Davidonchik/rustify` |

The macOS app is ad-hoc signed. See the [macOS guide](https://github.com/Davidonchik/rustify/blob/v0.2.2/MACOS.md#running-on-a-mac) for first-launch instructions.

[Full changelog](https://github.com/Davidonchik/rustify/compare/v0.2.1...v0.2.2) · [License and third-party resources](https://github.com/Davidonchik/rustify/tree/v0.2.2#license-and-third-party-resources)
