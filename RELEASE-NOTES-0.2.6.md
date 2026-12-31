# Rustify Mobile 0.2.6 — arm64 test build

- Branch: `android-mobile-0.2.6`
- Commit: `5a3b6f5`
- Version: 0.2.6 (versionCode 20600)
- Package: `io.github.twinighted.rustifymobile`
- APK: `android-out/Rustify-0.2.6-arm64.apk`
- Size: 37,893,718 bytes (36.13 MiB)
- SHA-256: `ad11da5f8dd1d3aeed0bc45691965d4074d914272e8bfc799dff82af16f8e586`
- Signed with v2 + v3 schemes, arm64-v8a only, targetSdk 36.

## Install
1. Copy the APK to the Poco X8 (Android 16 / HyperOS 3).
2. Allow install from unknown apps when asked.
3. Check the file SHA-256 matches the value above before you install.
4. Open Rustify and allow notifications when asked.

## What to test on the phone
- Cold start: GPU splash plays once (exact Spotify mark, no text), holds until the UI is ready; returning from the background shows no splash.
- Launcher icon: green circle with three black waves on a clear background, drawn as a circle.
- Sign in with Spotify Connect. Use the proxy panel if your network needs it.
- Full player: big album art over the song-colour glow, title, artist, progress bar with elapsed and total time, round glass transport buttons, shuffle (off, shuffle, Smart Shuffle), repeat, lyrics, Canvas, download, DJ, queue, favourite, swipe down to the mini player.
- Bottom tab bar: sliding bubble, hold and drag bends the glass and blurs only the strip behind the bar; glass opacity, outline opacity, pulse settings, AMOLED idle, reduce motion/blur/blend, tab labels.
- Settings, downloads, playlists, albums, artists, search (Enter submits), sleep timer (minutes, end of track, off) across a track change, DJ, normalize.
- Custom CSS page: try the True Black, Dracula, and Nord presets, then edit and save your own CSS.
- Background playback: lock the screen, pause and resume from the lock screen or headset, skip tracks, check the notification; progress stops while hidden; no battery use when paused or hidden.
- Touch only: no keyboard shortcuts, no equalizer, no spectrum, no Discord on Android.
