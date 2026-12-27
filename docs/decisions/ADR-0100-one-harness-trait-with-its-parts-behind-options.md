# ADR-0100: One harness trait, its parts behind options, and one control for each way a session came to be

Status: proposed; amended by ADR-0108, ADR-0114, ADR-0116, and on 2026-12-26 for Pi (below)
Date: 2026-12-24
Supersedes: ADR-0010
Amends: ADR-0099

## Context
ADR-0010 asked for a thin adapter and none was built. Claude Code's names are read in the node, the hub,
the core and `ctl`, and what can be done with a session is asked of three ladders of `is_spawned /
is_wrapped / else`. Pi and ACP come next (`docs/cleanup-plan.md`, phase E).

[[EXP-20261224-mey4tg]] put a `crates/harness` with the trait of the plan's section 3.1 under the node,
with Claude Code behind it, and ran the node's and the hub's suites as they are: every test passes, none
changed. The trait did not stay as drafted. What did not fit, and what each became, is below. A second
harness, made in the shape of ACP, ran through the same spawner and the same holds, which is where three
of the changes come from.

## Decision
`crates/harness`: pure, no IO, no runtime, no clock. One module per harness. The node drives with it;
the hub reads old records with it.

```rust
trait Harness {                                    // what every harness has
    fn id(&self) -> &'static str;
    fn caps(&self, origin: Origin) -> Caps;        // Spawned | Wrapped | Bare
    fn accepts(&self, model, effort) -> bool;      // both may be typed at a terminal
    fn invocation(&self, &Launch) -> Invocation;   // arguments, environment (and files, with Pi)
    fn api_env(&self, route) -> Env;
    fn needs(&self, state: &Path) -> Needs;        // of a sandbox
    fn driver(&self, &Launch) -> Box<dyn Driver>;
    fn probe_model(&self) -> Option<&str>;         // for a turn run to hear the account's quota
    fn stop_task_prompt(&self, task) -> Option<String>;      // where no request stops one
    // what one may lack
    fn records(&self) -> Option<&dyn Records>;
    fn observer(&self) -> Option<&dyn Observer>;
    fn terminal(&self) -> Option<&dyn Terminal>;
}
trait Driver {                                     // one per session, with state
    fn open(&mut self) -> Vec<String>;             // a handshake's first lines
    fn encode(&mut self, Control) -> Result<Sent, String>;   // the lines, and the name its reply will have
    fn decode(&mut self, line) -> Vec<Signal>;     // Fact | Gate | Reply{to, ..} | Say(line) | Ready{session, caps}
}
trait Records {
    fn path(&self, config, cwd, id) -> PathBuf;    fn beside(&self, records) -> Option<PathBuf>;
    fn read(&self, raw, main) -> Option<Record>;   // parsed once: kind, id, whether it is kept
    fn facts(&self, &Record, &mut ParseState) -> Vec<Fact>;
    fn memory(&self, config, project) -> Option<PathBuf>;    fn project(&self, raw) -> Option<String>;
    fn restore(&self, to: Place) -> Box<dyn Restore>;        // from(place), then line(raw) -> Option<line>, text(..)
}
trait Observer {
    fn settings(&self, HookEndpoint, timeout) -> Value;
    fn hook(&self, body, &dyn Files) -> Option<HookEvent>;   // facts, a gate, "read the records now"
    fn decision(&self, &Gate, &Decision) -> Value;
    fn discover(&self, config, &dyn Files) -> Vec<Found>;
    fn letter(&self, &Found, config, mode, text, &dyn Files) -> Option<Letter>;  // to a session's mailbox
}
trait Terminal { fn keys(&self, Intent, &View) -> Result<Keys, String>; }
```

**What differs from section 3.1, and why**

| Drafted | Is | Because |
|---|---|---|
| `discover(config_dir)`, hooks and keys that read files | `Files`: a harness asks the node for the head of a file or a directory's list | the crate has no IO; at the hub no file is there |
| `caps()` | `caps(origin)`, and `Ready` may bring them | what can be done differs by how a session was started, and an ACP agent says what it can in its handshake |
| `decision(d)` | with the `Gate` | the answer to a question is the tool's input with the answers in it |
| `encode -> Vec<String>` | `Sent{lines, reply}` | a reply has to find who asked |
| `decode -> Fact, Gate, Reply, Ready` | also `Say` | context is asked for after each turn; a handshake has a next step; a prompt waits until there is a session |
| `driver()` | `driver(launch)`, and `open` | what Claude Code takes as arguments, ACP and Codex take on the stream, after a handshake |
| `Steer` beside `Prompt` | one `Prompt` | the driver knows whether a turn runs, and which of its harness's two words that needs |
| where the records are, on `Observer` | `Records` | a spawned session has them, and ACP has neither |
| `restore(records) -> Vec<FileWrite>` | an object lines are pushed into | they come from the hub over an asynchronous stream, and an iterator would block on it. The place it is told of names the memory's project too, beside ADR-0099's machine, directory and home: in 15 of 110 transcripts here a line names it before the one that records it |
| `keys() -> Vec<KeyStep>` | `Keys{steps, keep, note}` | the file typing changes, with a pure function of its text before and after, is data as the keys are |
| a `Task` fact | `Started`, `Ended`, `Output`, `Running(list)` | two of three sources give the whole list, where a task left out has ended |
| nothing | `letter` | a session started by hand is prompted through its messaging socket |
| nothing | `Mark`, and one machine for turns, no harness's (ADR-0101) | no source knows a turn's end alone |

**Gates.** A tool call to be decided is a `Gate`, from a hook, a harness's stream or the node's own
question tool. All are held in `Pending`, which answers with a `Decision` (allow, deny, answers, or
leave it to the terminal); whoever opened the gate puts it in its own words. The node's MCP question
tool stays the node's: a harness is told of it at launch and says how a session is given it.

**`SessionControl`** has three implementations: `Spawned` (the driver), `Wrapped` (keys through `saarthi
run`), `Bare` (the mailbox and the pid). What a kind cannot do is a default method that refuses, with
why. An account switch is the node's proxy's and asks nothing of a harness.

**What a harness is not asked.** An account's quota from its provider's endpoint, and its login, belong
to the provider (section 3.3 of the plan). A usage probe is a launch with one prompt.

## Amended on 2026-12-26: what Pi needed
Pi is the second harness (`crates/harness/src/pi`, `pi --mode rpc`, 1.11 and later). Its driver, its records and its launch went behind the trait as it was, but for these. The real one
runs against each of them in `crates/hub/tests/pi.rs` and `crates/node/tests/boxes_pi.rs`.

| Was | Is | Because |
|---|---|---|
| `Invocation.private`, one text for the file `Launch.private` | `Invocation.files`, paths beside `Launch.beside`, and `begins`, the records as they are to begin | Pi has no permission modes: what holds its calls is an extension of ours, a file that is written anew at each start, which the session can read and not write. It goes on with a session file that it is given, and names a new one itself unless the file is there with our id in it |
| nothing | `Launch.records`, `word`, `now` | the file is named on its command line; the extension proves by a word that no one else knows that it is the one which is loaded; the crate has no clock and no chance |
| `open` says something first | a start waits for `Ready`, 12 s at most, and `Signal::Unfit` or the process's end refuses it, with the last lines of its stderr | **it fails closed**: no prompt goes to a Pi whose extension has not said its word, and whoever started it hears why. For an agent that shakes hands a session is there once it has |
| one program and one configuration directory for a node | each harness has its own (`Sessions::and_harness`), and in a sandbox a folder by its name (`folder`) | two harnesses on one machine |
| nothing | `takes_accounts` | Pi has no use for the hub's accounts until ADR-0108 is built. A start under one is refused, and told to pick `local`. ADR-0108's `takes` is to replace it |
| tool rules are passed on as they are | `is_rule` | Pi knows a tool by its whole name alone. A rule like `bash(git *)` would allow and forbid nothing, and nobody would be told |
| a switch of model is sent and forgotten | the node waits for the reply where a driver names one | Pi says no to a model that it does not know |

**The modes are ours**: `manual` runs what reads in the session's directory and asks for all else, a tool that nobody here knows too; `acceptEdits` also writes there, but in no place with a dot before its name, as something runs what is there by itself; `bypassPermissions` asks nothing.
A path is judged by where it leads, by the disk's own names: a link that leads to nothing is asked about, as a write would make a file there; so is one with a dot at the top of the directory for what it leads to, and a file that has a second name. Dots are looked for in the name and in the place. They cannot be switched while it runs, so `caps.modes` is empty.

**Nothing else is loaded beside our extension.** Pi loads extensions of the person's, of the project's and of packages into one process, and one that is loaded after ours can change a call that was allowed. So it is started with `--no-extensions` and `--no-approve`: the project's `.pi` is not read, whatever its settings say. The
price is that the person's own extensions are not there in a session that saarthi starts.

## Alternatives considered
- **For Pi, an extension in `~/.pi`** that a session at a terminal has too: it would see those as well, and it would be one file among others that a session can write. Left for when somebody misses it.
- **One flat trait with defaults**, as drafted: ACP would implement eleven methods to say it has no
  records, no hooks and no terminal, and the node would call them.
- **The crate reads files itself**: simpler to write, but the hub links it to read records whose files
  are on other machines.
- **An async trait**: nothing in it waits. The node owns every wait.
- **The interrupt as steps sent by the node**: it must not stop halfway if the link to the wrapper
  drops, so the wrapper runs it. Best is one message with all the steps of any intent; wrappers from
  before it would ignore it in silence, so that waits for the cut-over.

## Consequences
- By method, on paper, against Pi's RPC, Codex's app-server and ACP: only `letter` could be implemented
  by Claude Code alone. `api_env` takes a unix socket today, which only Claude Code takes:
  [[EXP-20261224-mey4tg]] leaves the route's type to the experiment on Pi (EXP-E2). Subagents' files
  (`beside`), the closing guesses (`Mark::Soon`) and the mark in a suggestion's transcript are used by
  Claude Code alone, and cost the others nothing.
- Codex, ACP and Pi name a session themselves (`Ready`), so a session needs saarthi's id and the
  harness's: the plan's rule 1 of section 4.
- A node with two harnesses needs the harness on each session, not one for the node, as the spike has
  it.
- Built since, with the suite rewritten where a test named what has gone. What the node still has under
  Claude Code's name is said in `docs/architecture.md`, *Known gaps*.
- The trait changes until a real ACP agent has run on it (EXP-E3).
- In a session on the host the gate is a guard rail and no wall, as Claude Code's modes are none: a command that a person allowed can do what they can. Our extension's file is written anew at each start, and is read once.
- Pi takes a model id that it does not know at a start, and cannot restore it when the session goes on: it then takes its own default, which the session's model shows.
