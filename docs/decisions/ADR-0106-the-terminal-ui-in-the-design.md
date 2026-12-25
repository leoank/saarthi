# ADR-0106: The TUI has the design in its cells, on the terminal's own ground unless a theme is asked for, and asks the terminal what it can draw

Status: proposed
Date: 2026-12-25
Amends: ADR-0102, ADR-0097

## Context
ADR-0102 gave phone, terminal and hub one design; the TUI still has its old colours, six ways to show what is chosen and three marks
for a prompt. Its people run it in kitty, WezTerm, Ghostty, Terminal.app and tmux, each on a ground of their own choosing.
[[EXP-20261225-c28vgz]]: only kitty draws the design's Hindi, by its text-sizing protocol (OSC 66), and a cursor report tells whether
it did; printed plainly no two terminals agree how wide a word is. Every sign of the TUI is one cell everywhere, and tmux keeps
24-bit colours. Some terminals tell their ground (OSC 11), some do not.

## Decision
**1. The ground is the terminal's own by default.** The design's inks stand on it: dusk's on a dark ground, day's on a light one, as
OSC 11 says, and dusk's where it says nothing. No cell of the page has a background; what is chosen is lifted from the ground that
was told, by a tenth of the way to the ink. With `theme = "dusk"`, `"soot"`, `"lac"` or `"day"` the whole window has that theme's
ground, strips and surfaces.

Why not dusk by default: the ground is a choice each person has made for all their programs, often transparent, and a program that
paints over it is a window in the window. The owner chose dusk for saarthi's own pages; whoever wants it here says so in one line.

**2. One place says how things look.** `tui/theme.rs` has a style for each meaning (what waits, works, failed, passed, the place, what
is chosen, a rule, three steps of text) over the generated `tokens.rs`. No screen names a colour. It knows how many colours there are:
24-bit, 256 (the nearest), 16 (each role's name in `tokens.json`, and *dim* where that would be black on black) or none (`NO_COLOR`):
then weight, dimness and the signs carry it all.

**3. The terminal is asked once, before the first drawing:** its ground, whether OSC 66 moves the cursor as it should, and last
`CSI c`, which every terminal answers. That answer, or a second, ends it, and an answer that comes later still is not taken for keys. The Hindi is drawn only where the cursor moved. Nothing is
guessed from a terminal's name.

**4. Where it is chosen:** `theme` and `hindi` in `ctl.toml`, and `SAARTHI_THEME` and `SAARTHI_HINDI` over them for a try. `saarthi
ctl` reads the same file and is not changed by them. There is no settings page in the TUI, and a key for it would be one more.

## Alternatives
- **Dusk painted always**, as the drawings had it. See 1.
- **The Hindi printed plainly in Ghostty**, whose count agrees with ours. Another size and another place than in kitty, for a word that
  is an ornament beside its English: not worth a third form.
- **The terminal's name decides.** It says nothing inside tmux or over ssh, and grows old.

## Consequences
- A quiet ink of dusk can be under 4.5 to 1 on a ground lighter than dusk's. A theme asked for is within its limits always.
- A terminal that answers nothing costs a second at the start.
- An older `saarthi` refuses a `ctl.toml` with the new keys (`deny_unknown_fields`), so they are to be set once every `saarthi` on the
  machine is new.
