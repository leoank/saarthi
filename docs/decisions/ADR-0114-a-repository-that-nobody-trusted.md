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
The owner chose 3 to 6 on 2026-12-27, among following a repository always, never, and until somebody trusts it.

**1. Our hooks stay.** The node says `disableAllHooks: false` in what it gives by `--settings`, which goes before a project's settings also when those change later, and names its own address where somebody lists those that hooks may have. A person's own `disableAllHooks` stands, and the session says what comes of it. In 0.30.2.

**2. The own login goes where its person has it go.** In 0.30.2 by `saarthi-node hold`, which repeated the person's address and proxies before the project's. 3 does it by itself, as a project's variables are not read where nobody trusted it, and where somebody did it may name a gateway of its team's: `hold` goes.

**3. In a folder that is not trusted a session without a terminal follows its person's settings alone** (`--setting-sources user`), on the host and in a sandbox, whoever starts it: a client, an app, another session. Nothing of the repository's runs or answers then ([[EXP-20261227-5gr038]]), and what the person has for every folder goes on: their hooks, their servers, what an app lends.
- **Still read**: `CLAUDE.md` of the folder it starts in with its imports, `.claude/CLAUDE.md`, and the rules in `.claude/rules` that have no `paths` (`--add-dir <the folder>` with `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`). It is text, can mislead the agent as any file can, and runs nothing.
- **Lost**: the repository's hooks, helpers, servers, variables and rules for tools; its skills, commands, agents and plugins; `CLAUDE.local.md`; each `CLAUDE.md` above or below the folder; rules with `paths`; and of the person's own the servers that they added for this folder alone and what is in `.claude/settings.local.json`.
- **The session says so** where there is anything that it does not follow: a notice at its start, and a field that clients show for as long as it lasts. Where there is nothing it says nothing, and follows the person's settings alone all the same, as a hook may come while it runs.

**4. What is trusted is a folder, for one harness, on one machine.** The folder is the repository, also for its directories and for a worktree that it knows; outside of one it is the directory itself. A `.git` file that names another repository does not make it that one.
- **Folders that Claude Code has as trusted count**: `projects["<path>"].hasTrustDialogAccepted` in its `.claude.json`, for the folder or its repository, which is read and never written. A parent's does not count.
- **From the phone**: *trust this folder*, after it was shown what the repository would run. The node keeps it in a file of its own. It holds from the next start, also of the same session: what runs goes on as it was started.
- **It can be taken back** there, also where Claude Code has the folder as trusted.

**5. Trust is of what was seen.** The node remembers, for each of the files by which a repository runs something, a hash of what it said. **One that is new or says something else is asked about again**, and until then the folder is as one that was never trusted. One that was seen before is not, so going back and forth between branches asks nothing, and neither does taking a file away.
- **What is not known to run nothing counts** (amended on 2026-12-27; [[EXP-20261227-b85b7e]]). At first this was a list of the files and words by which Claude Code was known to run something. A review got past it in five ways in a day: a skill below the directory, a key of front matter written with an escape, a hook's `args`, a plugin's other files, a variable that names a program. Each new Claude Code can bring more, and a list of what is dangerous fails open. So:
  - **Every file counts, whatever its name, in every `.claude` of the folder**, at any depth, `node_modules`, ignored folders and git's own directory too, and every `.mcp.json`; outside of a repository also the `.claude` of the directories above, up to the home. All of it, by its content. Claude Code finds a skill wherever it read a file, by a link too.
  - **The one exemption is a text for the agent**, or every reworded skill would be a question: a `.md` without a command in it (`` !`…` ``, ` ```! `), and whose front matter is nothing but lines of `key: text`, with keys that were tried and run nothing (`name`, `description`, `argument-hint`, `when_to_use`, `version`, `license`, `author`, `color`, `model`, `effort`, `tools`, `user-invocable`, `disable-model-invocation`). An unknown key, an escape, a list, an anchor, a tag, a text over several lines, an odd beginning: the whole file counts.
  - `` !`command` `` runs before the agent has the text, when a rule allows it: the file's own `allowed-tools`, the repository's, the person's, or `acceptEdits` for some. That is no question to anybody, so such a text counts.
  - What a program of this machine writes for itself is no news as long as git does not keep it: `.log`, `.lock`, `.pid`, `.tmp`, `.jsonl`, `.DS_Store`.
- **Also the programs of the folder that any text in those files names**, in arguments and variables too, by the whole text and by each of its words, tried from every place that it may be meant from: else a pull could change what runs and not what is said. Not the rules for tools (`allow`, `ask`, `deny`), which name files and run none.
- **A directory of the folder that a setting names**: that of a marketplace counts whole, as Claude Code runs a plugin's hooks from there; any other, in `PATH` for one, with what git keeps in it, as what is built there comes by no pull. Not one that a command is given, or each change of `src` would be a question.
- **All of it is shown**: what is recognised in its words, a command with all its arguments, variables and settings with their values, as a command can stand in one; and the rest as files that may run something, with their text. Of an address the login and the query are left out and marked. The person's own `settings.local.json` may have a key of theirs, so its variables have no values where git says that it does not have the file; without git an archive may have brought it, and all is shown.
- **A look has an end, whatever a repository brings**, as it is taken before anybody trusts it: each directory is gone through once, a further link to it counts as itself, and there is one budget for names, files, bytes and words, and ten seconds at the most. The worst that was thought of took 3.4 s, in a debug build.
- **A worktree that the repository knows of** has its files by their paths in it, so that a new one asks nothing when it says what was trusted.
- **Of `settings.local.json` not the tools and servers that its person allowed, as long as the file is theirs**: Claude Code writes them there itself, each time that somebody at a terminal says *don't ask again*, and each would be a question on the phone. They are shown. **Where git keeps the file it comes with the repository, and all of it counts**, or a pull could allow every tool unasked. The node reads the index by itself, as git runs what a repository's settings name; one that it cannot read counts as having the file. Without git nobody can tell, and the file is taken for the person's.
- Not what those programs read or call in their turn, what `npm run` finds, nor a marketplace's plugin.
- **Trust in Claude Code is no word on where the login and the conversation go.** What a person typed and what Claude read is theirs as much as the login. So a folder stands as not trusted until somebody has seen it here, when the repository's settings name an address, a proxy, a certificate, a key, headers or a helper that makes a login; a switch to Bedrock, Vertex, Foundry or another provider, or what belongs to one, its region and resource too, as they are a part of the host's name; or telemetry (`OTEL_…`, `CLAUDE_CODE_ENABLE_TELEMETRY`). And **any variable that is an address, whatever it is called** (it has `://`), as nobody here knows all the names: a `DATABASE_URL` is asked about once, too. All of it may have come long after the trust. That keeps what 0.30.2 promised of the own login (2).
- For a folder that Claude Code trusts, what is there at the first start of a session by the node is what was trusted; from then on it is asked about like any other, which Claude Code itself does not do.
- **Those programs can be read before they are trusted** (the owner, 2026-12-27): their text comes with what names them, from the same read that the hash is of. At most 64 KiB of each and 512 KiB together; of a longer one it is said that there is more, of one that is no text that it is none. One that a link leads out of the folder to is not read, and where it leads to is what is remembered. What a hash is of is always the whole file.
- Who trusts names what they saw, and the node refuses when it is not that any more.

**6. A person trusts, and for a machine of theirs.** The policies have an action for it, `TrustFolder`: its machine's owner, and an admin, may; to look at what a folder would run is the same right, as that shows the person's files. Never an app, whatever its grant, nor a session, nor the client of a machine, which every program of its user can use, an agent's too (ADR-0109, 10). Whoever is let to start sessions on somebody else's machine may not either: the trust would hold for its owner's sessions.
On the host this is a guard rail and no wall: a session there is the person, and can write the node's file or Claude Code's.

**When the hub is away** the node goes by its record, and starts sessions as it would with it. Nobody can be asked then; a folder is trusted at a terminal of the machine, in Claude Code, unless it was already and has changed.
**Resuming** looks anew, at the folder as it is now. A session that was started in a trusted folder goes on without the repository's settings when something has changed, and says so; and the other way round. **A fork** goes by its own folder on its own machine, and has nothing of its parent's trust; so does a session that another starts.

**Other harnesses** say which files count for them and how they are started in a folder that is not trusted. Of Pi nothing of a project's is loaded, so it asks nothing. Codex is always told that the folder is not trusted (ADR-0116), so for now it asks nothing either. A trust for one is none for another, which runs other things.

## Alternatives considered
- **The guide alone.** It is true and nobody reads it before they start a session from the phone.
- **The person's settings alone, always.** Simple, and takes a team's hooks and servers from those who trust them.
- **To hold each call that a project's hook allowed.** No hook of ours can: of several answers *ask* goes before *allow*, but with `-p` an *ask* is refused at once and the person never hears; and it would undo what the person's own rules allow, as ours cannot tell whose the *allow* was.
- **One hash for a folder.** Every branch would be a question, and so would a file that was taken away.
- **To write Claude Code's own trust.** It has no content in it, it is another program's file, and it would let the repository's rules for tools and its plugins in at the terminal too, which nobody was shown.
- **To ask before the session starts.** It would wait for a person who has just put their phone away. It starts with less, and says so.
- **To hash all of the repository's `.claude`.** Each change of a skill's text would be a question. It is what is done now but for such a text.
- **To know better what runs something**: to read YAML as Claude Code does, and add the five. It closes what was found and not what will be.
- **`--bare`**: the project's `env` and helpers go on, and the keychain is not read, so an own login does not work.
- **`disableAllHooks: true`**: ours are off too.
- **A sandbox for whatever is not trusted.** The better wall, and wants a profile that a machine may not have. With one the first point is bounded and the other three are not.

## Consequences
- What cannot be read whole can be trusted by nobody: settings, servers or a text of more than a megabyte, a folder of more than a million names, or more than 20,000 files or some 60 MB in its `.claude`s. Else a hook could hide where nobody saw it. Nor can a folder that has the person's home in it, which is not gone through: there Claude Code has little but the person's own anyway.
- Each start, and each look, walks the folder by its names. On a Mac nixpkgs with its 90,000 names takes 0.4 to 0.5 s, and 0.8 s the first time; Linux with 100,000 takes 0.1 s, this repository 0.03 s. From a disk that has not been read since the machine started it is more: Linux took 9 s once, in one thread ([[RUN-20261227-b8te7j]]).
- A first session in a repository that was only ever opened from the phone has less than before, until somebody trusts it. That is the question a terminal would have asked. An app that starts sessions in folders of its own making has the same, and lends them what they need.
- Trusted by saarthi and not by Claude Code, a repository's rules that allow tools, its plugins and its agents' own hooks and servers still wait: Claude Code goes by its own word for those. The guide says so.
- In a trusted repository its hooks may answer for the person, and the guide says so.
- A change while a session runs in a trusted folder is followed by Claude Code unasked, as before; the next start asks.
- Nothing of the hub's record changes: what a session lacks is part of its state, and the trust is the machine's.
- A node from before this says that it does not know the question; a hub from before it hands nobody's trust on, and the notice is all there is.
- Not tried: a login in the keychain, of which a stored one in a file stands for it; Linux with the real program; whether a project's `PermissionRequest` hook that allows is waited for by ours when both are asked (a refusal of ours went before it); a side request of a hub's session, which carries the dummy, through a project's proxy.
