# ADR-0097: One file of design tokens

Status: proposed; amended by ADR-0102
Date: 2026-12-24
Amends: ADR-0068

## Context
Each surface has colours of its own. The app has the blue flame (ADR-0068, ADR-0076); the TUI's
accent is still the terracotta the app left in November, under a comment that says "as in the
app"; the admin page has another terracotta, one for light and one for dark; the guide has the
indigo it was copied with from yajna's; and the launcher icon has a fourth. Nothing says what a
colour is for either: the app names its amber *hot*, the web its orange *accent*. The owner is
about to choose a design by looking at candidates on real screens (`docs/cleanup-plan.md`,
section 11), and the choice has to reach every surface at once.

## Decision
- **One file, `design/tokens.json`**, in the Design Tokens Community Group's format of 2025.10,
  so that Paper and other tools can read it. It has 22 colour roles named for what they are for
  (`bg`, four surfaces, two lines, three texts, the accent with its core and what is written on
  it, `attention` for what needs the owner and nothing else, `ok`, `bad`, `code-bg`, `selection`, and
  a hue for each of the app's workspaces), three tints, eight text styles, a space scale, three
  radii, durations and springs, and the glyphs. Each colour also names one of a terminal's 16.
- **It starts as today's app**, value for value. The accent has a second value for a light page,
  the one the app's Material scheme already had as `inversePrimary`: on white, the dark theme's
  accent is too pale to read.
- **`cargo xtask tokens` writes each surface's copy**: `Tokens.kt` in `:ui`, `tokens.xml` for
  Android's resources, `tokens.rs` in the TUI and `design/tokens.css` for the admin page and the
  guide. The copies are committed, as the proto code is, so no build runs the generator, and a
  test in the workspace's suite fails where a copy is not what the file says.
- **`Flame` stays for now as the app's names for the tokens**, so that no screen changes with this;
  it goes as the screens are rebuilt.
- **A terminal takes only what it can show**: colours, glyphs and spinner frames. Radii, alpha and
  fonts are not in `tokens.rs`.

## Alternatives considered
- Style Dictionary or another token tool: it wants Node, which nothing else here does, for four
  short templates.
- Generating at build time: Gradle, cargo and mdBook would each need the generator first.
- Material's own roles as the source: they have no name for "needs the owner", and the TUI and the
  web would translate from a phone's vocabulary.
- Overwriting `res/values/colors.xml`: a file of its own, beside `Tokens.kt` in name, is plainly
  generated.

## Consequences
- A colour changes in one edit and one command, on every surface that reads the tokens. The
  handful in the app's Material scheme that no role covers (the containers' text, the error's
  container), the boot log's and a few in the screens are still written by hand; they go with
  the components.
- The format spells a colour twice, as components and as hex. The generator refuses a file where
  the two differ and says what the components should be.
- `design/` is part of the workspace's source in the flake: editing a token rebuilds it.
