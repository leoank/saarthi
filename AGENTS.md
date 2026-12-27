# For agents that work on saarthi

saarthi is a command centre for coding agents: a daemon on each machine (`crates/node`) reports its
sessions to one hub (`crates/hub`), and a phone app (`android/`), a terminal UI (`crates/cli`) and
the hub's web page watch and steer them. It is in daily use by the person who owns it, "the owner"
below.

## Read first

- `docs/architecture.md`: what is there and how it works.
- `docs/decisions/`: one record a decision (ADR), with its reasons. Search it before you change how
  something works; the reason is often there.
- `notes/README.md`: the project's notebook, with its phases. Experiments, runs and session pages
  are beside it. Follow `.claude/skills/yajna/SKILL.md` when you write there.
- `docs/design/README.md`: how it looks and why, before you touch anything that is seen.

## Rules that hold here

- **The dev shell has the tools.** Run everything as `nix develop -c <command>`. What is missing
  goes into `flake.nix`.
- **The live system is off limits.** The daemon, the shells and the hub that run on this machine or
  others are in use. Do not restart, stop or write to them, nor to `~/.claude`, `~/.config/saarthi`
  or `~/.local/state/saarthi`. Test against a hub, a node and folders of your own. Stop only
  processes that you started, by their pid. Never print, copy or commit a token.
- **An experiment before a decision.** When a choice rests on how something really behaves (Claude
  Code, a phone, a terminal), write the question and your predictions as an `EXP` page before the
  first probe, then run it. When a prediction that the plan rests on fails, stop and say so.
- **An ADR before the code that rests on it**, `Status: proposed`, with its row in
  `docs/decisions/README.md`.
- **The docs travel with the feature.** What a user or an app's author sees changes in the same
  commit as `docs/guide/src/` and `docs/architecture.md`.
- **The least code that does it.** Match the style around it. Leave alone what your task does not
  need.
- **One commit a concern**, by explicit paths, as it lands. `type(scope): what, and why when it is
  not obvious`, lowercase after the prefix; no trailers, no attribution, no emoji. Never push,
  amend, rebase or stash, and make no branch, unless you were asked to. Others may work in the same
  tree: leave their files.
- **Your report says what is true**: what was tested and how, what failed, what was skipped, what
  you decided that the owner might have decided otherwise.

## Before a commit

| Changed | Must be green |
|---|---|
| Rust | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` |
| `harness/codex`, or the Codex in `spikes/35-pi/tools.nix` | `nix develop .#codex -c cargo test -p saarthi-hub --test codex`, where a sandbox can start |
| `design/tokens.json` | `cargo xtask tokens`, then `cargo test -p xtask`; commit the generated files with it |
| the design, its drawings or its tools | `nix run .#design -- check` |
| `docs/` | `nix build .#docs` (every link of the guide resolves) |
| `notes/` | `nix develop -c yajna validate` |
| `flake.nix`, or before a release | `nix flake check` |

Set `CARGO_INCREMENTAL=0`; the target directory grows fast. Never weaken a test to pass it.

## How we iterate on design

The design was found in seven rounds, and this is what made them work. `docs/design/history.md`
tells them, with the mistakes.

1. **References first.** Ask what the owner likes to look at before you draw. Say what you see in
   it: structure, share of colour, line. Learn from it; trace or embed nothing.
2. **A brief for each round**, in this order: the owner's words as they were said; what is settled
   and is not opened again; what failed and *why, in numbers* where it can be measured; what to
   deliver, the most important first.
3. **Two or three answers that truly differ**, on real screens with the same content, beside what is
   there today. Never a sheet of colours, never a description: the owner decides by looking.
4. **One HTML file with everything in it**, that opens from disk without a network, with invented
   names only. A script draws it from `design/tokens.json`; start from `design/tools`.
5. **The checks are green, and then you look.** `nix run .#design -- check`, then each screen
   enlarged three times: as somebody who works in it all day, as an illustrator, and as somebody who
   reads the Hindi. Throw out what fails and say what you threw out. What the owner
   turned down had passed the checks of its day.
6. **At most four questions that can be answered by looking**, each with your pick and your doubt.
7. **Write the owner's words down the same day**, as they were said, and what follows from them.
   When a verdict holds a principle, find its number and make a check of it.
8. **Settled is settled.** Do not bring back what `history.md` lists as rejected, unless the owner
   does.

Where a round's record goes:

| What | Where |
|---|---|
| The page that was shown | `yajna data add <folder> --project PRJ-0001`, one bundle a round. Never into git |
| Asked, shown, said, kept, rejected, learned | a section in `docs/design/history.md`, and its two lists |
| What is now true | `docs/design/README.md`, its pictures by `nix run .#design -- pictures` (1.5 MB in all at most) |
| Values | `design/tokens.json`, and the recipe in `design/tools/derive.py` |
| How it is drawn and checked | `design/tools` |
| A decision that changes an earlier one | an ADR |
| The work itself | your session page in `notes/agents` |
