# Design

How Replix looks and why. The values live in `src/app.css`; the icon rules are in
[AGENTS.md](AGENTS.md) under "Icons". What the app is for is in [PRODUCT.md](PRODUCT.md).

## Design language

- **Feel**: one black sheet, as in the icon, on a lighter desk. The only colour on it is the
  clips' own.
- **Surface**: two grounds, told apart at first glance. The page with its top line is the dark
  sheet (`--canvas`); the rail, with the recorder on top of it, is the desk (`--desk`). On both
  everything lies flat, without cards. A fill means one of three things: this is chosen, this
  is a field to write in, or this is the main thing to do. Everything else gets its fill only
  under the pointer, the open page in the rail too: that one is marked by the two bars. Only the
  settings have more fills, see below.
- **Shape**: one corner, 10 px. 6 px for small things and for rows inside a menu. Fully round
  only for knobs, dots, the check on a picture and the play button.
- **Colour**: near-black greys, text at three strengths (ink, muted, ghost), one accent. The
  accent is silver like the mark until the person picks another. Red takes things away or says
  what went wrong; a second red shows a running session. In the editor one lilac marks moments
  in time (markers, slow parts, a track's own ends, texts).
- **Type**: Inter only. 13 px, 12 px for the quiet second line, 15 px for the title in the top
  line, 18 px for a section of the settings, 20 to 22 px for a page's own heading. Weights 400,
  500, 600. Digits are tabular, so running times stand still. No capitals for labels.
- **Motion**: 140 to 240 ms, ease-out. Things fade, slide or blend; nothing just appears. An
  icon that changes blurs into the next one.
- **Signature**: the mark is the recorder. At the left of the top line its two bars light up
  in turn while Replix keeps the last moments. Paused, a pause sign takes its place; when
  recording fails, a red alert with the words in red. In the setup it fills up in two steps:
  the bars, then the play symbol. Its two bars stand in front of the open page and, in the
  settings, of the chosen option; drawn out to a band it shows how much a clip holds.
- **Never**: cards around cards, a box behind an icon, pills, labels on top of a clip's
  picture, a second bar under the first, frames around what is chosen, gradients for looks.

## One line on top

There is one bar, 48 px high (`--bar`), and it belongs to every screen in the same order:

1. the recorder (mark, game, state; opens the recording menu). It is as wide as the rail below
   it. Without a rail, or with a folded one, only the sign is left and its words are in the
   tooltip, so a clip's own title starts at the left,
2. what the page shows (its title and a quiet word on it),
3. what can be done with it, the main action last,
4. settings and the window's buttons.

`TitleBar.svelte` draws 1 and 4 and lies over the page. The page draws 2 and 3 in an element
with the class `topline`, which keeps clear of both ends. Its empty parts carry
`data-tauri-drag-region`. A new screen starts with a `topline` and never adds another bar;
selecting clips swaps the content of the line instead. What lies below starts at the same edge
in the library and in the settings.

## The sheet and the desk

- The desk is the whole window's ground (`.shell` in `App.svelte`), and the sheet lies on it
  behind the page. Where they meet there is only the change of tone and the sheet's rounded
  corner at the top: no line, no shadow.
- Beside the library and the settings the sheet starts at the rail's edge (`--side`) and slides
  with it when the rail folds. From one of the two to the other it stands still.
- The editor, a running session and the setup have no rail: there the sheet slides over the
  whole desk (`--beside` runs from 1 to 0), and off it again on the way back.
- The rail has no fill of its own, and neither has the recorder at rest. What the pointer is on
  there, and the open recorder, get `--desk-point`; `--surface` is for the sheet and would be a
  dark hole on the desk.
- The open page keeps to its two bars and the stronger word, without a fill.

## The mark, taken apart

- **The bars** (`Bars.svelte`), a short and a tall one, mean one thing: this is the one.
  They stand in front of the open page, in the rail and its flyouts, and in front of the chosen
  option in the settings; nowhere else. Their place is kept free, so nothing moves when they
  come and go. A shut group that holds the open page carries them on its heading.
- **The band** (`Band.svelte`) is a row of bars that runs into the play symbol. The tall ones are
  what a clip would hold: filled in the accent while they are being kept, grey outlines while
  nothing runs yet, none when recording is off or fails. `kept()` reads that from the
  recorder's state; the band never shows a value of its own. It stands where a clip's length is
  chosen or explained: in the recording menu, in the settings, in the library before the
  first clip and in the setup step about the key. In the menu it writes the length only when
  neither the sentence nor a button there says it.
- Each doubling of the length adds the same few bars, from 15 seconds to 10 minutes. The band
  moves when the length or the state changes and stands still otherwise.

## Settings

- All sections stand on one page, one below the other, each under its own heading. The rail
  leads to them, and its two bars show the section being read.
- Every choice here lies on a faint well (`--well`, only inside `set-page`), so the page shows at
  once what can be changed. The options of one choice share a well (`Segmented` with `well`); the
  chosen one has the two bars in front of it and the stronger word, not a fill of its own.
- The rows use the whole width of the sheet. From 1000 px of it, which the window has when it
  first opens, they stand in two columns, so a name is never far from its control. A row with
  many choices (`set-wide`) takes both columns until 1300 px, `set-whole` always does. The band
  stands with the clip length.
- An opened program lies on a light fill with everything that belongs to it.
- Icons stand free, without a box behind them.

## Parts to build from

| Class or component | For |
| --- | --- |
| `topline` | the page's part of the top line |
| `side`, `side-row` with `Bars` | the rail beside the library and the settings |
| `Band` | how much a clip holds |
| `menu`, `menu-row`, `menu-note`, `menu-gap` | every menu, list and small panel that floats |
| `btn` (`primary`, `ghost`, `danger`), `icon-btn` | buttons |
| `field` | something to write in |
| `set`, `set-row`, `set-line`, `set-text` | a row in the settings or the setup; `set-line` where it starts with a sign |
| `Segmented`, `Switch`, `Slider`, `Select` | choices |
| `fade`, `pop`, `rise`, `swap` in `src/lib/motion.ts` | how things come and go |

- On the right of a row in the setup the words and glyphs share one edge; a control's fill
  reaches 10 px past it, the row's own fill under the pointer 18 px, so the two never touch. In
  the settings the wells share the edge, and the row's fill reaches 12 px past them.
- The rail folds to 60 px (Ctrl+B or Cmd+B). Its icons stay where they are; the words fade
  first, then the edge slides.
- A menu holds what the thing under the pointer can do, in one or two words each, and what
  deletes comes last, in red, apart from the rest. A menu about one track or one text says its
  name once, on top, and not again in the entries.
- In a menu the chosen entry has the stronger fill and a check at the right; the pointer's fill
  is weaker, so the two are not mixed up. The flyouts of the folded rail belong to the rail and
  use the bars.
- The recording menu says in one sentence what is being kept, and the band draws it. What to
  record needs no heading below that.
- Under a clip: title, star and length on the first line; state, game, time and tags on the
  second, with a dot between them. A clip not opened yet has a 6 px dot before its title.
- In the editor the play button stands in the middle of the window, under the picture's own.
- Words beside the icons for picked clips go when the language or the window leaves no room.

## Tokens (Graphite)

| Token | Value | For |
| --- | --- | --- |
| `--canvas` | `#0f0f11` | the sheet |
| `--desk` | `#28282d` | the desk: the rail and the recorder above it |
| `--overlay` | `#18181b` | fields, lanes |
| `--surface` | `#202024` | under the pointer |
| `--raised` | `#222226` | menus, notes, dialogs |
| `--hover` | `#313137` | rails of switches and sliders |
| `--ink`, `--muted`, `--ghost` | `#f0f0f2`, `#b9b9c1`, `#95959f` | text |
| `--accent` | `#d5d5db` | the main action, what is on |
| `--danger` | `#ff9797` | taking away, errors |
| `--live` | `#ff6257` | a running session |
| `--mark` | `#c3b6f0` | moments marked in time |
| `--radius`, `--radius-sm` | `10px`, `6px` | corners |

`--chosen`, `--menu-point` and `--desk-point` are mixed from the ink, so they follow each theme.
Every theme has its own desk, about 1.3 : 1 against its canvas. Ghost text reaches 4.5 : 1 on
canvas, desk, overlay, surface and raised in all six themes; on a chosen or pointed-at fill the
quiet words step up to muted.

## Exceptions

- The outer corner of a picked clip is `--radius` plus its 5 px of padding, so both corners run
  side by side.
- The close button turns the system's red under the pointer.
- The hatching over removed parts and the split swatches of the themes are drawn with
  gradients: they show something, they are not decoration.
- The full-screen player darkens the lower edge of the picture so its controls can be read.
- Colour swatches show the chosen one with a check, since a fill would hide the colour.

## Preferences this rests on

Compact. Icons outlined, filled when on. Corners round but not pill-shaped, as in the icons.
