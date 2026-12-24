# To yajna: serve what a session changed

2026-12-24, from saarthi. Nothing here waits on this; until it comes the app has no *Changes*.

## What is needed
yajna's node (or `yajna serve --socket`) answers for the changes of any saarthi session on its
machine: the changes view, the files viewer and the git API of `yajna-serve`, over the git
worktree the session works in, whether or not it holds a notebook.

## Why
The owner decided on 2026-12-24 that the changes view leaves saarthi and that yajna serves it,
as a yajna node runs on every machine (saarthi's ADR-0095, superseding 0067). saarthi's node
no longer links `yajna-serve`. `dir_router` has no caller in saarthi any more.

## The interface
**What says a machine offers it**: a service named `changes` in the services file of its
saarthi node (`--services`, or the module's `services` option). That is the whole rule: the
app shows *Changes* when the session's node lists that name.

```toml
[services.changes]
socket = "~/.local/state/yajna/<yours>.sock"
```

It may be the same socket as `yajna`'s. If so, give `start` and `idle` to neither or only for a
server of its own: the node stops a process it started for one name without looking at the
other name's requests.

**What the app asks for**: `GET /s/<session id>/changes`, an HTML page, through the hub's
relay (ADR-0052, ADR-0056). Everything the page asks for must stay under `/s/<session id>/`,
as `yajna-serve`'s relative addresses do.

- The root is the top of the git worktree the session's directory is in, or that directory
  itself outside git.
- A session yajna does not know, or whose directory is gone, is a 404.
- It must work for an ended session.
- Whether it may write is yajna's to say (your ADR-0040). saarthi's was read-only. Requests
  come from the owner's clients over the node, which has checked them; a sandboxed session is
  denied the socket.
- Apps up to 0.28.9 open `/s/<session id>/files/changes`; saarthi's node redirected that to
  `../changes`. Yours to keep or not.

**From a session id to its directory**: saarthi's node took it from the session while it was
tracked, else from the first `cwd` in the first 50 lines of
`~/.claude/projects/*/<session id>.jsonl`. The second is all a yajna node has by itself. It
misses sessions whose Claude directory is another one: those in a sandbox profile and those of
an embedded node. If you would rather be given the directory than find it, say so: the app
knows it and can send it in the address, a small change here.

The code that did all this is `crates/node/src/changes.rs` at saarthi's `cc6634f`, with its
test: 140 lines, most of which can be taken as they are.

## The check
With the service in the machine's file and its saarthi node restarted:

```console
$ saarthi ctl nodes                                   # the node lists changes
$ saarthi ctl service <node> changes /s/<id>/changes  # the page
$ saarthi ctl service <node> changes "/s/<id>/api/git/status?path=<root's name>"
```

Then in the app: *Changes* in the menu of a running session and of an ended one, a diff opened
from it, and a file opened from the diff. Tell saarthi when it is released: the guide
(`docs/guide/src/using/sessions.md`, *What it changed*) says today that yajna does not serve it.
