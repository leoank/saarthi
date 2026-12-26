# ADR-0112: The command line has a verb for each thing, JSON that does not change, and exit codes; an agent's MCP server keeps to its own sessions

Status: proposed
Date: 2026-12-26
Amends: ADR-0103, ADR-0110

## Context
`saarthi ctl` grew a command for each call of v1. It names a session by its node and its id, prints lines for people, and ends with 1 for whatever went wrong. A script reads those lines, and an agent has nothing of its own (`docs/cleanup-plan.md`, section 4).

ADR-0103 gave every call one way to fail, which a program can go by, and `saarthi-client` makes a call again whose answer was lost. The command line has to hand both on. The owner's scripts and habits rest on `ctl`.

## Decision
**1. Verbs stand at the top**, `saarthi start`, `send`, `wait`, `show`, `ls`, `allow` and the rest, over `saarthi-client`. A session and a request are their ids. A test lists the calls of control v2, and fails for one that has neither a verb nor a reason why not. What is an
admin's stays with `ctl` until `saarthi admin` comes with the invites (ADR-0109).

**2. `ctl` stays as it is**, its names, its lines and its codes. The guide has a table of which verb does the same.

**3. `--json` on each**: an object a line. Every key is there each time and `null` when it has nothing to say, so that a script finds out at once that it asks for a key that is none. Keys and words are added, and none is renamed, given another type or taken away. The forms are types of their own
(`verbs/forms.rs`) and not the messages of the API, so that the one can change without the other. The guide's `reference/json.md` is where they are written down: a test reads each example there into its type and writes it again, and compares.
A cursor is one opaque text.

**4. A failure is an object on stdout** with `--json`, and its words are on stderr always.

**5. The exit code** says what a script can do about it: 0 done, 1 it cannot be done so, 2 the time is over, 3 refused, 4 not there and nothing done, 5 the turn did not come to its end, 6 it may have been done, 7 it waits for a person, 64 a command line that makes no sense. clap's 2 could not be told from a time that is over.

**6. While a turn is waited for, stderr says that the session waits for a person, and for what.** `--until request` ends the wait there.

Of a held call that line has the first line, and says how much more there is; `ls requests` has all of it. A person allows what they read.

**7. What a session wrote is printed to be seen.** Without `--json` one function (`plain.rs`) lets nothing of it through that a terminal obeys but the ends of lines and tabs. JSON has the text as it is, with the controls escaped. `ctl`, `connect` and `why` do the same at a terminal, and print to a script what they did before.

**8. What is empty.** An empty mode, model, account or profile was not said, as a variable of a script that was never set. An empty prompt, name or id is refused: there is nothing that it could mean.

**9. `saarthi mcp`** speaks MCP on stdin and stdout, by hand: it is five kinds of message. It offers `start`, `send`, `wait`, `show`, `ls` and `interrupt`.
- To the hub it is the client whose token it runs with, and can do no more.
- It keeps to the sessions that it started, which it knows by the label `mcp=<name>` *and* by their launcher, as any client may set a label. `--every-session` opens the others.
- It has a list of modes, `manual`, `acceptEdits`, `plan` and `dontAsk`: `auto` is refused without `--auto`, `bypassPermissions` without `--bypass`, and a word that it does not know always. A start that names no mode, or an empty one, is in `manual`, as the person's own setting might be the one that asks nothing. `--profile` holds every start to one profile.
- `allow` and `deny` are there only with `--decide`.
- Nothing in it touches policies, people, tokens, accounts or quotas, or ends, deletes or labels a session.
- A fork that somebody makes of one of its sessions does not get its label from the hub: an owner who works with the same token would have it steered by the agent.

**What was open until a session was a caller of its own**, which it is since 2026-12-26 by its own socket (ADR-0110, *As built in the node*), and is open still for an agent outside a session: the hub cannot tell an agent's calls from its owner's. All but the first and the last are the server's own manners. An agent with a shell on the host reads the token's file and runs `saarthi allow`. What holds today is a client of its own with policies, and a sandbox that has neither the file nor the hub.

## Alternatives considered
- **`ctl` made over into the verbs**: one set of names, and every script of the owner's to be changed on the day.
- **The protos' own JSON** (`pbjson`): no types to write, a dependency more, `camelCase`, keys that are missing when they are empty, and a public form that changes with the API's messages.
- **A failure on stderr alone**, as `gh` has it: a script then reads two streams to learn why.
- **An MCP library** (`rmcp`): some twenty crates for a loop over lines.
- **Allow and deny offered to all**, as the plan had it: an agent could let its own held call go on without a person.

## Consequences
- A `wait` with no cursor goes by the latest prompt that the hub knows of. Right after a `send` that may be the one before, as the prompt comes to the hub by the session's transcript: `--wait` and the cursor are right. The guide says so.
- A question that stands only at a session's terminal, which has no request, is not told of while a turn is waited for.
- A hub of 0.30.0 serves every verb but `quotas`, which says that the hub is older.
- `send --queue` cannot be waited for. The cursor that it gives is of now, and the turn that is over next is another's; the hub would have to say which turn a queued prompt began.
- Not there yet: what a session is lent (`Extras`: variables, MCP servers), as a command line shows it to every program of the machine.
