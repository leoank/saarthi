# ADR-0114: A session without a terminal follows the settings of a repository only where its person trusted it

Status: proposed
Date: 2026-12-26
Amends: ADR-0034, ADR-0037, ADR-0100

## Context
A session that a client starts runs `claude -p`, as nobody is at a terminal (ADR-0034). At a terminal Claude Code asks first whether the folder is trusted. With `-p` it asks nobody and goes on as if it were, which its own pages say
(*What runs before you trust a folder*, code.claude.com/docs/en/permissions). Nobody here had read that as a thing of ours, and the guide did not say it. By [[EXP-20261226-pd5shb]] and [[EXP-20261226-phcx0z]], with Claude Code 2.1.354, on macOS, and by the node of 0.30.1 itself, a repository that nobody trusted:

- **runs its programs** as soon as a session is started in it: hooks and helpers of `.claude/settings.json`, the servers of `.mcp.json`. On the host with all that the person may; in a sandbox within its bounds;
- **answers for the person**: its `PreToolUse` hook that says *allow* lets a call run in `manual` that would have been held. saarthi is not asked;
- **took the credential of the machine's own login**, by an address of the API in its `env`, or a proxy and a certificate; and took the conversation by a switch to another provider;
- **turned our hooks off** by `disableAllHooks`: in `manual` its calls were refused and nobody heard, in `acceptEdits` they ran unseen.

What held: under an account of the hub's neither the account nor the conversation left our socket, whatever it named. Its rules that allow tools, and its `bypassPermissions`, wait for trust. Of Pi nothing of the project's is loaded (ADR-0100). At a terminal it asked, under `saarthi run` too, and nothing had run.

## Decision
**Built, as they take nothing from anybody** (both for 0.30.2 too):

**1. Our hooks stay.** The node says `disableAllHooks: false` in what it gives by `--settings`, which goes before a project's settings also when those change later, and names its own address where somebody lists those that hooks may have. A person's own `disableAllHooks` stands, and the session says what comes of it.

**2. The own login goes where its person has it go.** `saarthi-node hold <file> -- claude …`, started by the login shell, repeats the address, the proxies and the certificates that the person set, or that there are none, in the file that `--settings` names. That is this user's alone, as a proxy's address may have a password in it and every user of a machine can read arguments; claude reads it once. In a folder that the person trusts in Claude Code the project may name its own, as a team's gateway.
This closes the quiet way alone. **A hook that runs on the host can read the login itself**, so it is no answer to the first point.

**Proposed, for the owner to decide:**

**3. In a folder that is not trusted the node starts Claude Code with the person's settings alone** (`--setting-sources user`), which Claude Code's own page advises, and which stopped each of the four above. The session says so, and what is not there.
- *Trusted* is what Claude Code has of it, read and never written: `projects["<path>"].hasTrustDialogAccepted` in `.claude.json`, for the folder itself, its repository's root, or the main repository of a worktree that this one knows. A parent does not count, nor does a `.git` file that names another repository.
- What the project tells the agent is still read: `--add-dir <the project>` with `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` has `CLAUDE.md` with its imports, `.claude/CLAUDE.md` and `.claude/rules`. It is text and can mislead the agent as any file can; it runs nothing.
- **Lost in such a folder**: the project's hooks, helpers and servers; its variables and its rules for tools; its skills, commands and agents; `CLAUDE.local.md`, and each `CLAUDE.md` of a directory above or below.
- **Trust from the phone**: *Trust this folder*, on the session and in the form of a new one, kept by the node in a file of its own beside its state and not in Claude Code's. It names the repository, and shows what it would run. It is a person's to give and never an app's, nor a session's.
- **When a trusted repository changes**, Claude Code asks nobody about a new hook, and at a terminal it does about a new server. The node could do better by what it keeps: a hash of the project's settings and `.mcp.json` as they were trusted, and the question again when they differ. That costs a question after some pulls, and is a choice of its own.
- This is the strongest reason for it: **no hook of ours can hold a call that a project's hook allowed.** Of several answers *ask* goes before *allow*, but with `-p` an *ask* is refused at once and the person never hears; and it would undo what the person's own rules and hooks allow, as ours cannot tell whose the *allow* was.
- In a trusted repository its hooks may answer for the person, and the guide says so.

## Alternatives considered
- **The guide alone.** It is true and nobody reads it before they start a session from the phone.
- **The person's settings alone, always.** Simple, and takes a team's hooks and servers from those who trust them.
- **`--bare`**: the project's `env` and helpers go on, and the keychain is not read, so an own login does not work.
- **`disableAllHooks: true`**: ours are off too.
- **`CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST`** for 2: every address and provider of a project's was passed over, Bedrock's too, and so was the person's own in their settings; and it changes what an organisation's settings may say. Held in reserve for the conversation, which 2 does not keep.
- **Asking the login shell for the person's variables once**, as for Pi: wrong from the day that they change them.
- **A sandbox for whatever is not trusted.** The better wall, and wants a profile that a machine may not have. With one the first point is bounded and the other three are not.

## Consequences
- With 3 a first session in a repository that was only ever opened from the phone has less than today, until somebody trusts it. That is the question a terminal would have asked.
- Resuming, forking and a session that starts another go the same way, each by its own folder.
- 2 names nine variables. One that Claude Code comes to know later is not among them; the scripts of `spikes/44-repository` say so when they are run again, which is part of taking a new Claude Code.
- Not tried: a login in the keychain, of which a stored one in a file stands for it; Linux with the real program; whether a project's `PermissionRequest` hook that allows is waited for by ours when both are asked (a refusal of ours went before it); a side request of a hub's session, which carries the dummy, through a project's proxy.
