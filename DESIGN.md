# Design

Stint is a time clock with a ledger under it. The person using it has other work to do, so
the screen answers one question at a glance: is the clock running, and for what?

## Rules

1. **Amber means the clock is running.** The band under the tabs fills with amber on every
   screen while it runs and pales during a break. Nothing else may be amber or yellow, which is
   why project colours have no yellow.
2. **One primary button per screen**, in pine. Everything else is outlined; icons on their own
   are plain.
3. **Filled rows are quiet, the blank row is open.** Fields lose their borders once they hold
   something and show them again on hover and focus.
4. **Solid shapes are recorded time, outlines are containers or breaks.** This holds for the
   ruler, the icons and the app icon.
5. **Flat.** No gradients, shadows, blur or tint-on-tint cards. Structure comes from lines and space.
   The corner widget is the one exception, see Windows.
6. **Motion only answers an action**, takes 120 ms, and is off when the system asks for less.
   The one confirmation is the check mark that appears when a note is saved.
7. **Light only.**

## Tokens

All in `src/styles/tokens.css`. Use the names, never raw values.

| Token | Value | For |
|---|---|---|
| `--paper` | `#edf1ee` | Behind everything |
| `--sheet` | `#ffffff` | Ledger, fields, the resting clock |
| `--ink` | `#10231f` | Text, strong lines, focus ring |
| `--quiet` | `#485d57` | Secondary text; at least 4.5:1 on every background it is used on |
| `--line`, `--edge` | `#cbd5d0`, `#7b8f88` | Dividers; borders of controls (3:1) |
| `--pine` | `#14463c` | Primary buttons, current tab |
| `--amber`, `--amber-dim` | `#ffc247`, `#ffe6b0` | Running; on a break and the running row |
| `--danger` | `#a3301e` | Deleting, rows that can't be imported |
| `--series-1` … `--series-7` | | Projects, in this order. The order keeps neighbours apart for colour-blind readers, so don't rearrange it. Later projects share grey. |

**Type.** Barlow at 400 and 600; its semi-condensed cut for figures, always with tabular
numerals. Four sizes: small 13, body 15, title 20, clock 36. The fonts ship with the app in
their Latin subset, which covers English and German.

**Space.** Steps of 4: 4, 8, 12, 16, 24, 32, 48.

**Icons.** `src/app/icon.ts`, on a 20 unit grid with 2 unit strokes, square ends and sharp corners.

## Windows

The layout works from 320 px wide and at 300% zoom. Below 640 px, rows stack the note under the task
and buttons keep only their icon, with the name still read out. Content stops widening at 1216 px.
Check both languages: German runs longer.

The corner widget is 208 by 276 px and grows with the zoom. It holds the clock, one list and at most three
buttons; anything more belongs in the full window. It fills with amber like the band. The 60 ticks around the
clock are the minutes of the current hour. It floats over other programs, so it follows Windows rather than
the rest of Stint: 8 px corners, round buttons, and on Windows 11 the system's own blurred glass. `--glass`
keeps enough colour for the text to stay readable over anything. Where there is no glass, it is solid.

## Words

Plain verbs, sentence case. A button says what happens and the result uses the same word. German uses
"du". Every text is in `src/app/i18n.ts` or `t!(…)` in Rust, always in both languages.
