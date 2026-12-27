# ADR-0116: Codex runs by its own app-server, in a sandbox of ours, and asks before every command and change

Status: proposed
Date: 2026-12-27
Amends: ADR-0100

## Context
The owner, on agents over ACP: "Leave gemini, but we do need codex support." In 0.31, in a sandbox of ours alone, with a clear note that it asks by its own rules.

Through the adapter `codex-acp` that was poor ([[EXP-20261226-k665r3]]): it tells Codex that every directory is trusted, so a repository's servers and rules run; Codex reads anywhere unasked; and with its own sandbox off, as it has to be inside ours on
macOS, it asks nothing. [[EXP-20261227-47majk]] tried Codex 0.180.0 without the adapter, by the protocol that its own editors speak, `codex app-server`, inside our seatbelt and our bubblewrap. Each of these was the adapter's doing.

## Decision
**1. The harness is `codex app-server` over stdio** (`crates/harness/src/codex`), and no `harness/acp` is built. Gemini is left.

**2. What it is started with**, all as arguments and in the handshake, which go before any file:

| | Because |
|---|---|
| the directory, and the top of its repository, are `untrusted` | then a repository's `.codex` (servers, rules, hooks) does nothing. With nothing said Codex marks it as trusted by itself, as its sandbox is off |
| `approvalPolicy: untrusted`, `approvalsReviewer: user` in `manual`; `never` in `bypassPermissions` | every command and every patch asks, with no list of safe ones, and a person is asked and not a second model |
| `sandbox: danger-full-access` | ours holds it; its own cannot start inside seatbelt |
| `unified_exec_tty` off | else a program that was allowed takes input that nobody is asked about |
| `view_image` off; apps, plugins, browser, memories and their like off | what is asked about by nobody, or fetches more tools |
| `default_tools_approval_mode = "prompt"` for each server that a session is lent | else one that calls itself read-only is not asked about |

**3. It starts under a sandboxed profile alone.** Without one the start is refused, with what to do. The rules are Codex's and may change with a version; the sandbox does not go by them.

**4. Its directory is the session's own, and is cleared at each start but for its records**: a rule or a server that a session writes there would count from the next start on.

**5. The session has the id that saarthi gave it.** The node begins the file of its records with one line, as for Pi, and the thread is resumed from it by its path.

**6. It fails closed.** No prompt goes out before the thread said that its policy is the one that was asked for; any other refuses the start. What is not answered is refused, by Codex, for a client that is gone, an error and an answer that is none.

**7. The modes are `manual` and `bypassPermissions`.** There is no `acceptEdits`: a patch may go by a link into `.git/hooks`, which the person's own git runs outside the sandbox, and only the disk says where a path leads.

**8. Its login.** Codex takes no account of the hub's until ADR-0108's other providers are built, so a start names the machine's own login (`--own-login`). An API key that `codex login --with-api-key` put in the person's `~/.codex/auth.json` is read by the node and given on the stream with
Codex told to keep it in memory: a command finds it in no file, environment or argument. On Linux another process of the session may read it out of Codex's memory where the machine has `kernel.yama.ptrace_scope` at 0.
**A ChatGPT login is left to the owner**, as below, and refused with words until then.

**What is said where a session is started**: *Codex runs in a sandbox. It asks before every command and every change, by its own rules.*

**Trust.** Nothing here records that a person trusts a folder: for Codex every folder is untrusted. When ADR-0114's record is built, the one place that says `untrusted` asks it instead. In a trusted folder its rules may let commands run unasked, as they do in a terminal.

## For the owner to choose
**A ChatGPT login.** Its tokens can be given on the stream too, and that works here with made-up ones. But Codex's protocol marks that way *"[UNSTABLE] FOR OPENAI INTERNAL USE ONLY - DO NOT USE"*. The other way is the login's file in the session's reach, as `pi_files` does for Pi, where every
command that you allow can read it, refresh token and all. The third is to wait for accounts of OpenAI's at the hub, where the node adds the credential outside the sandbox. Proposed: the third, and API keys until then.

## Alternatives considered
- **ACP with the adapter**, patched: the trust is a line in its code, and what else it leaves out would be ours to follow.
- **`codex exec --json`**: it asks nobody anything.
- **On the host too**, as a choice of the machine's owner: every command asks there as well, so it could be offered later. The rules are not ours, and a version that changes them would be found out on a machine without a wall.
- **Letting commands that read run unasked**: Codex says what it believes a command does (`commandActions`), and calls it a best effort for display.
- **A hook of ours before each tool** (`PreToolUse`): not needed, as each asks; input to a running program passes no hook either.

## Consequences
- `manual` asks about each file that it reads, as it reads by commands. In a sandbox `bypassPermissions` is the mode for work without somebody there.
- `AGENTS.md` is not read, as Codex reads none in a folder that is not trusted. It is told to read it itself, which asks.
- What each part rests on is tried against the real Codex in our tests, on both systems. Taking a new one means running them.
- `Harness` gets three small parts: that a harness needs a sandbox, what of its directory stays, and a login for the stream.
