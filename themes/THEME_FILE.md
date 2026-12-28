# The CSS file of a theme

A theme of the app, like Spotify, comes with one CSS file next to `spotify.css` in this folder. The file
says who made it, what its sizes are, and what else of the app it changes. Themes are written in Rust and
the file is not the theme itself. A color theme is the other kind of CSS file: it only names colors and
goes with every theme, see [AGENTS.md](AGENTS.md#part-two-a-color-theme).

Two things have settings under **Themes > Appearance**: the corners and sizes, and the colors of the theme
in use.

Rustify is not a web page. There is no layout, no font, no picture, no `url()` and no other selector:
whatever is not named here has no effect. Text should stay easy to read on what lies behind it, at
least 4.5:1, and the background dark, because lines and lights are drawn in white over it.

## What the file can hold

Variables in `:root`, listed below:

```css
:root {
  --accent: #ff7ab8;
  --radius: 14px;
  --cover-radius: 4px;
  --cover-size: 180px;
}
```

Or these selectors, which do the same:

```css
:root { --accent: #ff7ab8; }
body { background: linear-gradient(#1b1830, #0c0b16); color: #f5eefc; }
button { background-color: #2a2540; color: #f5eefc; border-color: transparent; opacity: 1; }
button:hover { background-color: #3a3355; }
button.primary { background-color: #ff7ab8; color: #160f22; }
.surface { background-color: rgba(120, 100, 180, 0.22); border-color: transparent; }
```

## Corners and sizes

The last column is what Spotify has without the file. Sizes are in `px`. A value beyond the two ends is cut.

| Variable | Value | What it changes | Spotify |
| --- | --- | --- | --- |
| `--radius` | 0 to 42 | Corners of the panels. Spotify goes up to 24. | 12 |
| `--cover-radius` | 0 to 40 | Corners of a cover in a row of covers. Others follow by their size. | 8 |
| `--gap` | 4 to 28 | Space around and between the panels. | 8 |
| `--library-width` | 240 to 420 | Width of the library until the listener drags its edge. | 320 |
| `--row-height` | 38 to 72 | Height of a song in a list. | 50 |
| `--cover-size` | 110 to 260 | Width of a cover in a row of covers. | 155 |
| `--cover-space` | 8 to 40 | Space between those covers. | 20 |
| `--button-radius` | pixels | Buttons and chips are always pills now. Kept for older files. | none |
| `--blur` | pixels | Blur behind the glass. Kept for older files. | none |
| `--refraction` | 0 to 2, without `px` | How much the edges of the glass bend what is behind them. Kept for older files. | none |
| `--edge-light` | 0 to 2, without `px` | How bright the edges of the glass shine. Kept for older files. | none |

More rounded panels and covers look best together with a little more `--gap`.
