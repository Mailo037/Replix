# Design

How Replix looks and why. The values live in `src/app.css`; the icon rules are in
[AGENTS.md](AGENTS.md) under "Icons". What the app is for is in [PRODUCT.md](PRODUCT.md).

## Design language

- **Feel**: one dark sheet on a slightly darker desk. The only colour on it is the
  clips' own.
- **Surface**: two grounds, told apart at first glance. The page is the dark
  sheet (`--canvas`); the rail and the whole line on top are the desk (`--desk`). On both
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
- **Motion**: 140 to 260 ms, ease-out. Things fade, slide or blend; nothing just appears. An
  icon that changes blurs into the next one, a chevron turns. Menus grow out of what they belong
  to and leave faster than they came. What belongs to a row unfolds below it and pushes the rest
  down. When a clip comes or goes, the others glide to their new places. What is pressed gives
  way a little. With motion reduced, things only fade or stand where they land.
- **Signature**: the mark is the recorder. At the left of the top line its two bars light up
  in turn while Replix keeps the last moments. Paused, a pause sign takes its place; when
  recording fails, a red alert with the words in red. In the setup it fills up in two steps:
  the bars, then the play symbol. Its two bars stand in front of the open page; drawn out to a band it shows how much a clip holds.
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
  corner at the top: no line, no shadow. It starts below the line on top, on every screen.
- The line on top has its own `--surface` and `--chosen`, mixed from the desk (`.topline` and
  `.titlebar` in `src/app.css`), so its buttons use the same names as everywhere else.
- Beside the library and the settings the sheet starts at the rail's edge (`--side`) and slides
  with it when the rail folds. From one of the two to the other it stands still.
- The editor, a running session and the setup have no rail: there the sheet slides over
  all of the desk below the line on top (`--beside` runs from 1 to 0), and off it again on the way back.
- The rail has no fill of its own, and neither has the recorder at rest. What the pointer is on
  there, and the open recorder, get `--desk-point`; `--surface` is for the sheet and too
  light for the desk.
- The open page keeps to its two bars and the stronger word, without a fill.

## The mark, taken apart

- **The bars** (`Bars.svelte`), a short and a tall one, mean one thing: this is the one.
  They stand in front of the open page, in the rail and its flyouts, and nowhere else. Their place is kept free, so nothing moves when they
  come and go. A shut group that holds the open page carries them on its heading.
- **The band** (`Band.svelte`) is a row of bars that runs into the play symbol. The tall ones are
  what a clip would hold: filled in the accent while they are being kept, grey outlines while
  nothing runs yet, none when recording is off or fails. `kept()` reads that from the
  recorder's state; the band never shows a value of its own. It stands where a clip's length is
  chosen or explained: in the recording menu, in the settings, in the library before the
  first clip and in the setup step about the key. In the menu it writes the length only when
  neither the sentence nor a button there says it.
- The band is also a control (`onpick`): a click or a drag on it picks the length whose end is
  nearest, and the arrow keys go one length up or down. Under the pointer it shows what that
  length would add or give up, and a small note names it; in the
  recording menu the sentence above says it instead. It saves once, when let go. In the
  recording menu and the library a game with a clip length of its own gets the new one there.
- Each doubling of the length adds the same few bars, from 15 seconds to 10 minutes. The band
  moves when the length or the state changes and stands still otherwise.

## Settings

- One section at a time; the rail opens them, and its two bars show which one. A section is one
  to three panels of what belongs together. The heading, and a line about it, stand above the
  panel, not in it.
- A panel lies on a faint fill and is at most 720 px wide, so a name is never far from its
  control. They stand one below the other in the
  middle of the page, never side by side; only the settings are centred. This is the only page with panels; none lies inside another.
- Every choice here lies on a faint well (`--well`, only inside `set-page`), so the page shows at
  once what can be changed. A choice out of several is a `Select`, never a row of buttons; the one
  Replix comes with says "(default)" (`markDefault` in `src/lib/format.ts`).
- The band stands between the name and the clip length. A choice that follows from another (which
  display, which app) gets a row and a name of its own below it.
- An opened program lies on a light fill with everything that belongs to it.
- Every row starts with an icon of its own (`set-icon`), so it is found before it is read. Icons
  stand free, without a box behind them.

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
| `fade`, `pop`, `rise`, `swap`, `unfold` in `src/lib/motion.ts` | how things come and go |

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
| `--canvas` | `#19191c` | the sheet |
| `--desk` | `#101012` | the desk: the rail and the line on top |
| `--overlay` | `#212125` | fields, lanes |
| `--surface` | `#26262a` | under the pointer |
| `--raised` | `#29292d` | menus, notes, dialogs |
| `--hover` | `#39393f` | rails of switches and sliders |
| `--ink`, `--muted`, `--ghost` | `#f0f0f2`, `#b9b9c1`, `#95959f` | text |
| `--accent` | `#d5d5db` | the main action, what is on |
| `--danger` | `#ff9797` | taking away, errors |
| `--live` | `#ff6257` | a running session |
| `--mark` | `#c3b6f0` | moments marked in time |
| `--radius`, `--radius-sm` | `10px`, `6px` | corners |

`--chosen`, `--menu-point` and `--desk-point` are mixed from the ink, so they follow each theme.
Every theme has its own desk in the canvas's own tint and a step darker, so the page comes forward
and the rail stays back. Ghost text reaches 4.5 : 1 on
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
