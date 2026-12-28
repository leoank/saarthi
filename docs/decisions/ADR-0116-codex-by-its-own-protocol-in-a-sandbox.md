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
| the directory is `untrusted`, and `project_root_markers` is empty | then a repository's `.codex` (servers, rules, hooks) does nothing. With nothing said Codex marks it as trusted by itself, as its sandbox is off. Codex merges the person's own `projects` with ours and looks a trust up at each directory from the project's top down, and at a worktree's main checkout. With no top looked for the directory's own name, which is ours, is the first that is looked up and no other `.codex` is opened: **no trust of the person's counts**, by whatever name they gave it |
| `approvalPolicy: untrusted`, `approvalsReviewer: user` in `manual`; `never` in `bypassPermissions` | every command and every patch asks, with no list of safe ones, and a person is asked and not a second model |
| `sandbox: danger-full-access` | ours holds it; its own cannot start inside seatbelt |
| `unified_exec_tty` off | else a program that was allowed takes input that nobody is asked about |
| `view_image` off; apps, plugins, browser, memories, web search and their like off | what is asked about by nobody, or fetches more tools |
| no servers: a session in a sandbox is lent none | a tool that calls itself read-only is not asked about, unless its server has `default_tools_approval_mode = "prompt"`. One in the person's own `config.toml` is theirs to set so |

**3. It starts under a sandboxed profile alone.** Without one the start is refused, with what to do. The rules are Codex's and may change with a version; the sandbox does not go by them. The person's own `config.toml` is there if the profile names it in `codex_files`, and cannot undo what is said here.

**4. Its directory is the session's own, and is cleared at each start but for its records**: a rule or a server that a session writes there would count from the next start on.

**5. The session has the id that saarthi gave it.** The node begins the file of its records with one line, as for Pi, and the thread is resumed from it by its path.

**6. It fails closed.** No prompt goes out before the thread said that its policy is the one that was asked for; any other refuses the start. What is not answered is refused, by Codex, for a client that is gone, an error and an answer that is none.

**7. The modes are `manual` and `bypassPermissions`**, and since 2026-12-28 a session is switched between them, from its next turn on: Codex 0.180 takes other rules by `thread/settings/update` and says itself which it goes by, which is what the session tells. While a turn is at work that is refused, as the turn would go on by the old ones. There is no `acceptEdits`: a patch may go by a link into `.git/hooks`, which the person's own git runs outside the sandbox, and only the disk says where a path leads. If it says that it goes by any other rules, it is ended at once with a notice that says so: it might ask before nothing while the session still said *ask*.

**8. Its login is an API key, and nothing else for now.** Codex takes no account of the hub's until ADR-0108's other providers are built, so a start names the machine's own login (`--own-login`). The key that `codex login --with-api-key` put in the person's `~/.codex/auth.json` is read by the node
and given on the stream, with Codex told to keep it in memory: a command finds it in no file, environment or argument, and the file is in no sandbox whatever a profile names.
A ChatGPT login is refused at the start with the reason. The owner, who has one: "I use chatgpt login. we can wait untill hub can hold openai accounts." What that takes is below.

*What the key in memory rests on, on Linux*: where the kernel's `kernel.yama.ptrace_scope` is 1 or more a command is refused Codex's memory ([[EXP-20261227-47majk]]). **Where it is 0, a command that somebody allowed finds the key** ([[RUN-20261227-50raf3]]), and without Yama it is the same, and the session says so as it starts. Our sandbox cannot close that from
outside: Codex and what it starts are one user in one pid and user namespace, as Codex makes them and not we; `bwrap` has no word for it; a filter on system calls would stop `ptrace` and not the reading of `/proc/<pid>/mem`; and a process that is not to be read says so of itself after its `exec`, which Codex does not do in this mode.

**9. Another version is not taken for the same.** An older one than 0.180.0 is not started. A later one is, and the session says that saarthi was tried with 0.180.0 alone and that whether this one asks is not known. The tests run the one that the flake pins.

**10. `AGENTS.md` of the directory itself is told to it** with the first prompt's instructions, up to 32 KiB, as Codex reads none where nobody trusted. A link in it that leads out of the directory is not followed. It is as it was when the session began.

**What is said where a session is started**: *Codex runs in a sandbox. It asks before every command and every change, by its own rules.*

**Trust.** Nothing here records that a person trusts a folder: for Codex every folder is untrusted. When ADR-0114's record is built, the one place that says `untrusted` asks it instead. In a trusted folder its rules may let commands run unasked, as they do in a terminal.

## Open: a ChatGPT login as an account of the hub's
What the owner waits for. It is not what ADR-0108 has for OpenAI: that is an API key, which is the one thing [[EXP-20261226-rxf7fd]] tried. ADR-0108 left such a login to the machine, since it refreshes and a second copy revokes the first. Before it is decided anew these have to be answered, by an experiment with a real login, with its predictions first.
What is said here is from OpenAI's pages (read by a search on 2026-12-27) and Codex's source; nothing was run.

1. **May it be done at all?** OpenAI's page on authentication recommends API keys for programs, and has *auth.json* of a ChatGPT login for "trusted private automation" alone, with one machine or one serialized stream of jobs for each file, and by running Codex, **not by calling the refresh endpoint oneself**
   (<https://developers.openai.com/codex/auth>, <https://developers.openai.com/codex/auth/ci-cd-auth>). A hub that holds and renews the login for sessions on several machines is more than that says. Whether their terms allow it for a person's own sessions, and for people whom an account is shared with (ADR-0113), is to be read there, and perhaps asked of them.
2. **Can the hub hold and renew it?** The refresh token is spent by its use, and one that was used before is refused (`refresh_token_reused` in the source). So the hub would have to have the only copy, and a login of its own, as by a device code on the admin page; renew it before it ends; and keep the new one under its key before it uses it.
3. **Does Codex send its requests to the hub's address in that mode?** With the tokens on the stream it sent the model's requests to the address that a provider in its configuration names ([[EXP-20261227-47majk]], P11). But what its workspace allows it asked of ChatGPT's own address whatever it was told, and stopped when that did not answer.
   So: which requests go where, and what does Codex do without them?
4. **What dummy makes Codex behave as signed in with ChatGPT**, without the way that its protocol marks as OpenAI's own to use? The models, the headers with the account's id and the limits differ from a key's.
5. **What does it tell of the plan's limits**, in headers or in `account/rateLimits/updated`, for windows, alerts and quotas (ADR-0032, ADR-0111)?
6. **Is there a way that is meant for this?** An enterprise's admins can give *Codex access tokens* for trusted, non-interactive use, and there is workload identity. Neither is a personal plan's, as far as the pages say.

**Read since, on 2026-12-27; still nothing run.** OpenAI has a way that is meant for this, *Sign in with ChatGPT* (<https://developers.openai.com/siwc/token-sharing-open-source>), with terms of its own (<https://openai.com/policies/sign-in-with-chatgpt-terms/>, of 4 November 2026). It answers 1, 2, 4 and 6:

- It is there for all open-source apps that run where their user has them; one that is paid or hosted for others has to ask. The person needs Plus or Pro. *The owner has a free account (2026-12-28), so this way is closed to them, and nothing is built for it beyond the room that ADR-0108 leaves.* The app registers itself as the person signs in (OAuth with PKCE, `client_id=dynamic_agent_client`, scope `chatgpt.tokens.use.direct`), with no secret and no key. saarthi has no licence yet, so whether it is *open source* is the owner's to settle first.
- The token goes as `Bearer` to `https://api.openai.com/v1/responses`, with `store: false` and `stream: true`. **Codex's app-server is documented with it**, as a provider in its configuration that needs no login of Codex's. So the relay can put the token in, as it does for Claude, and Codex need not start anew each hour as it must with the token in its environment.
- A token lives an hour, the refresh token 30 days and is replaced at each use, so one place alone renews it. The callback is `127.0.0.1` alone: the person signs in on the machine with their browser, and hands the login over to a server of their own, which their page on self-hosted machines allows. The terms want it kept "local and under the user's control, not in a remote or managed environment"; a hub on the person's own machine is read as that here.
- **What the terms forbid is what the hub does with other accounts**: a plan is not shared, pooled or passed on, one person's plan answers no other person's requests, and accounts are not rotated to get round limits. So such an account can be shared with nobody (ADR-0113), and no session is moved to or from it because a limit was reached. For work in the background the person has to have agreed.

Open are 3 and 5, and whether all of it holds: an experiment with the owner's login, its predictions first.

## Alternatives considered
- **ACP with the adapter**, patched: the trust is a line in its code, and what else it leaves out would be ours to follow.
- **`codex exec --json`**: it asks nobody anything.
- **On the host too**, as a choice of the machine's owner: every command asks there as well, so it could be offered later. The rules are not ours, and a version that changes them would be found out on a machine without a wall.
- **Letting commands that read run unasked**: Codex says what it believes a command does (`commandActions`), and calls it a best effort for display.
- **A hook of ours before each tool** (`PreToolUse`): not needed, as each asks; input to a running program passes no hook either.

## Consequences
- `manual` asks about each file that it reads, as it reads by commands. In a sandbox `bypassPermissions` is the mode for work without somebody there.
- An `AGENTS.md` of a directory above or below is not heard of, nor a change to it while the session lasts.
- Codex's web search is off: nobody is asked about it.
- What each part rests on is tried against the real Codex in our tests, on macOS and on x86_64 Linux. Taking a new one means running them: `nix develop .#codex` has it, as it is 600 MB that nobody else needs, and `checks.boxes` fails without it.
- **On aarch64 Linux it was not tried.** The builders for it have no KVM for a machine of their own, and on the two hosts that were asked (Ubuntu 24.04) AppArmor refuses `bwrap` a network of its own. Codex, `bwrap` and its arguments are the same there; that is a reason to expect the same and no proof.
- `Harness` gets four small parts: that a harness is run in a sandbox alone, what of its directory lasts, the file with its login, and the project's file that it is told; and a driver can say something for the person to read (`Signal::Note`).
