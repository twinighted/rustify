# How to change the look of Rustify for one person

This guide is for an AI assistant that somebody asked to change how Rustify looks for them: another accent
color, darker panels, rounder corners, larger covers, less blur. It is CSS, it lies over every theme, it stays
on their computer, and nobody else gets it. No pull request.

It is no theme. Themes are written in Rust, and the only CSS that others can have too is a color theme, a file
with nothing but colors. For both, ask them to press **Copy guide for an AI** under **Suggest a theme** instead.

Two things need no CSS: corners and sizes, and the colors of a theme. Both have settings under
**Themes > Appearance**.

## What to do

1. Ask what should look different, unless they have said it already. One question is enough.
2. Write only what changes, a few lines. What the file does not name stays as it is.
3. Keep what is already in the file.
4. Save it as `custom.css`. If you cannot write files, answer with the whole file in one code block and say
   where it goes. **Open file** on the **Themes** page, under **Only for you**, opens it. **Custom CSS** has
   to be on there, and then the app follows every save at once.
5. Ask whether it looks right, and change it until it does.

Answer in the language they write in. You need no password, no token and no other file.

## What it can hold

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

Rustify is not a web page. There is no layout, no font, no picture, no `url()` and no other selector:
whatever is not named here has no effect. Text should stay easy to read on what lies behind it, at
least 4.5:1, and the background dark, because lines and lights are drawn in white over it.

The sliders for corners and sizes under **Themes > Appearance** lie over the file. If they were moved,
press **Default** there before you judge it.

## Corners and sizes

The last column is what Spotify has without the file. Sizes are in `px`. A value beyond the two ends is cut.

| Variable | Value | What it changes | Spotify |
| --- | --- | --- | --- |
| `--radius` | 0 to 42 | Corners of the panels. Spotify goes up to 24. | 12 |
| `--button-radius` | 0 to 24 | Corners of buttons and chips. 24 is fully round. The play button is always a circle. | 24 |
| `--cover-radius` | 0 to 40 | Corners of a cover in a row of covers. Others follow by their size. | 8 |
| `--gap` | 4 to 28 | Space around and between the panels. | 8 |
| `--library-width` | 240 to 420 | Width of the library until the listener drags its edge. | 320 |
| `--row-height` | 38 to 72 | Height of a song in a list. | 50 |
| `--cover-size` | 110 to 260 | Width of a cover in a row of covers. | 155 |
| `--cover-space` | 8 to 40 | Space between those covers. | 20 |
| `--blur` | pixels | Blur behind the glass. Kept for older files. | none |
| `--refraction` | 0 to 2, without `px` | How much the edges of the glass bend what is behind them. Kept for older files. | none |
| `--edge-light` | 0 to 2, without `px` | How bright the edges of the glass shine. Kept for older files. | none |

More rounded panels and covers look best together with a little more `--gap`.
