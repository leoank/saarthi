---
id: AGS-20261226-9d07s3
type: agent_session
schema_version: 1
title: "Phase D in the hub: who calls is found once, what the node lacks for its socket, and invites"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T08:33+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]], phase D, by "The order to build D2 to D8 in" of `docs/cleanup-plan.md`): who calls is found once, in a layer; what the node lacks for its socket ([[EXP-20261225-fwr5vj]]); invites without their screens. Before it three small things of the quotas: `Session.waits`, `at_quota`, and two sentences that read a share of the quota as a share of the window.

## What happened
- Step 1. A layer before every call of either control service finds a `Who` from the credential, another in the admin page from its cookie, and `Authz` asks a `Who` for everybody whom the call is made for, today the caller alone. The two ways that the hub had to ask of a client and of a person are one.
- A caller that the hub does not know is now refused by the layer and no more by each call. So an unknown caller who asks for a call that does not exist is told *unknown client token*, where it was told *unimplemented*.
- Its chain began as a list that could have been empty, and of nobody everybody is allowed everything. The coordinator saw it; it begins with the caller now.
- Step 2. Of the five things that [[EXP-20261225-fwr5vj]] found missing two were built with C3 (`Cursor.turn`, one id for a request at both ends). The other three are there now. Requests are said as facts at every end and not only while the hub is away: the word of an end can be lost with the link that carried it, and the hub then had it as *gone*.
- After the review of the egress lists found `/v1/../api/…` past the relay's check, the hub and the node were looked through for values that are checked in one form and used in another. Two were found, each with a test that was red: a request to `/v1/%6dessages` was counted by no quota, and a redirect of the API's was followed with the account's token wherever it led.
- A node of today at the released hub of 0.30.0, by hand: a request that came and went while that hub was stopped is on its record once it is back.
- And one of the same kind in the node: it followed a link that a sandboxed session put in its own directory, so that another session's conversation was on the hub as its own, which a resume writes back to where it can read it. Two agents mended it at the same time; the one of the sandboxes is the base, and hard links, the listing of `subagents/` and the shared memory came on top. The test puts the links and reads the hub's copy.
- Step 3. Invites: whoever joins makes the secret, the hub has its hash, and a code is spent once under many tries at the same moment. The first credential of a hub comes over a socket beside its database, so a hub starts without a token file. A machine keeps who it is in `identity.toml`, by `saarthi join` or from a secrets manager, and its node takes it, or another one, without a restart.
- A name that was another person's client's or machine's could be taken again, and what it had launched went with it. Nobody gets such a name now; a person's own name after they were offboarded is the same thing and is left in the plan for D7.
- The rule that a machine's client does no admin work holds whatever the policies say, and binds only those that an invite of a machine made. It is on in `authz/always.cedar`, and the hub's page shows it.
- `saarthi join <link>`, as the plan and [[ADR-0109]] had it, would show the code to every user of the machine by `ps`. It asks for the link, or reads it from a pipe.
- The end to end test found two things that no unit test had: `saarthi invite` ended in a panic for two groups of arguments of one name, and the verbs of C5 read the hub from `ctl.toml` by a way of their own and did not know the identity. A third came from reading the hub's code for the screens: a machine that had joined and lost the answer was locked out once the invite's ten minutes were over. Its test has that case now.
- Step 4. The machine's socket carries the calls of a list to the hub, and `saarthi` and `connect()` go by it when nothing else was given. The list is held against the protos by a test, so a call that comes new is decided on. What sets quotas and label rules is not on it: the hub refuses those to a machine's client anyway, and an identity file may hold a client that is none.
- A link in the place of `run` would have had the node open the directory that it leads to; it is taken away and never followed.
- Two nodes on one machine do not know of each other, so a sandbox of the one that is granted what is around the other's state directory reaches its socket. The guide says to deny it by hand. Nothing better was found that does not have every node write into the usual state directory.
- Step 5. The node answers its socket by itself while the hub is away, through the same lines and ids as the hub's commands. Two tests that the plan asked for, and two more: starts and prompts while the hub goes and comes, and a node killed while the hub is away.
- What was found on the way. Of a session whose events came before its report, as after a kill, the hub kept the labels that it was started with and lost its bounds: also of one that was started by way of the hub. A request that was answered without the hub was first said to be gone, by nobody, and only then whose the answer was. A node that was killed knew no more what it had begun a session with.
- A session begun without the hub is the machine's client's on the record. The ADR had it as the node's, which would have hidden it from whoever asks for their own.
- Before step 6, as other people are to use the hub: every call of control v2 was made as a member with one machine beside the owner at work (`crates/hub/tests/member.rs`), with what is theirs, with what is the owner's and with what is nobody's. Two things told a member of the owner's work in 0.30 as well: every push of an account's or a machine's usage went to every client, with the account's and the project's names, and `control.v1`'s watch told everybody who had answered whose request. The mark that a watch gives counted everybody's sessions. An invite and a credential named the admin's device.
- What a member's machine says was believed too far: a session that it said to run under the owner's account was counted there, and its windows were told as that account's.
- Step 6. An app and a session are callers of their own ([[ADR-0110]]). Every call is asked of all whom the caller acts for, in `Who::chain`. An app goes by an id with random digits that is given once; a session's line, whose it is and what stands above it, is written down before its machine is asked. The walk of a member's calls is made as an app and as a session as well, with what is their own person's beside what is a stranger's.
- Somebody who was offboarded still owned what they had, and the policies on what one owns ask for no role: a session of theirs at another's machine would have gone on calling. Nobody in no role is allowed anything now, by a rule of the hub's own.
- A policy as the guide had it, *nobody but the app answers its requests*, binds the app too once its owner is asked with it. The guide names the clients instead.
- Eight that live was to be counted at a start. Counted there alone, eight that had ended could be gone on with beside eight new ones; so it is counted at a resume as well, with those on their way.
- What a running session calls `default` a start calls `manual`, and refuses the other word. A session that started another in its own mode would have been refused by its machine.
- The hub takes the header by which a machine calls for a session, and nothing sends it before D5.
- After the coordinator's review: a session in `plan` gives work to those in `plan` alone, and no session changes a label that a quota goes by.
- Sharing an account ([[ADR-0113]]), before D5. `UseAccount` was asked of the machine alone; it is asked of the person whom the session is for as well, at each request and again after a wait at a quota. A refusal there was a 403 and is the 402 now that ends a turn after one request.
- A quota of a person's needs whom each session is for, and a machine could have left it by naming no session: such a request is the machine's owner's now.
- What a revoked client had launched fell to the owner of its machine at the next start of the hub, as only clients that are there were read. On her own machine nobody would have noticed.
- The policy on resuming named the account and held nobody: the one before it allowed everything on one's own session. No account was spent by it, as the relay asks the machine; it is a `forbid` now.
- D7, played through as two people with a hub, two machines, the page, `saarthi` and the terminal UI, with a stand-in for claude, from the invite to the offboarding. No test had shown any of these:
  the terminal UI ended in a panic when a machine went on alone for a while, as a cache took one from a number that was none; an admin's phone rang for every member's session; what an offboarded person had running
  stayed live in everybody's lists for good; a machine whose credential was over said that the hub was away. And much was unsaid: whose an account or a session is, that there is no account, why a turn had failed.
- The owner has a name (`--owner`). Written into every row at one start, so nothing is read under two names; for the way back to 0.30 the hub is started once with `--owner owner`.
- D6. An app's one credential links its node too, when its grant has `own_node`. The first test of it found two mistakes of its own making: a stopped link that was waited for twice, a panic in the hub, and a link that
  was ended without the node being shown as away.
- A session on the host has a list of the node's environment and not the whole. The list is longer than [[ADR-0110]] had it, as no login shell sets the ssh agent or where a moved `~/.claude` is.
- With it the guards are gone too by which a system's profile sets `PATH` once, so a login shell on nix-darwin sets it anew. The test of the sandboxes had its stand-in on the node's `PATH`, and **the real `claude` was
  started in its place**, at most four times, with `--resume` of a session that it does not have, in the owner's own home. It made no project folder there; whether a hook of the owner's ran is not known. The test has a home of its own now.
- The second person's way was gone once more after the invites' page and the app's join had landed, on the page as both of them: a member could not invite her first machine, as the page showed *machines* only to who had one.
  Her phone was `saarthi join`, which has the app's calls; the app itself was not run.
- What the play had left open is mended, but for what has to be drawn. A credential that was good once is told that it is over, by its hash; a made-up one hears what it always did. An account that is shared is not used by itself:
  a session went on the machine's own login without a word, and now says so as it starts.
- No test's node finds the machine's `claude` or `pi`: each names its program, and a test reads the tests for it. Pi was asked of the login shell by every test that has a machine's node, which nobody had seen.
- A call that names a session beside a client's credential is refused. It was the client's own before, who may more.
- The change from 0.30.1 to 0.31 was rehearsed whole, in both orders and back at each step ([[EXP-20261226-qc8ea6]]). Nothing was lost. A machine with a token file does not go on alone when the hub is away, which had been taken for granted of 0.31.
- The node's own `token_file` is left out of 0.31: a profile's does what 0.30 did.
- H6: the hub's page behind a feature, by moves and gates alone.
- E4, before the relay: [[EXP-20261226-rxf7fd]]. Two things that ADR-0108 took for granted were wrong. A handler of Pi's that throws does not stop a request, so another provider's model would have been paid by the person's own login; and Pi needs a key to start, which the dummy can be. A way back would have had an
  older hub send an OpenAI key to Anthropic, as it reads the row and not its provider: the sealing keeps it from that.
