---
id: AGS-20261207-kvxh8s
type: agent_session
schema_version: 1
title: Fold compaction summaries the app cached before it knew them
model: claude-opus-5-5
harness: claude-code
started: 2026-12-07T18:05+00:00
finished: 2026-12-07T18:47+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-07
author: agent:claude
---

## Task

The owner installed the app with the compaction change (commit 642f4a5) and still saw a
compaction's summary in one chat as an unfolded prompt. Find why and fix it.

## What happened

- Every summary line in this Mac's transcripts carries `isCompactSummary` (Claude Code
  2.1.289 to 2.1.333); the node and hub keep the whole line; the core and the app's row
  renderer handle it. Claude Code also writes the summary again in a newer `api-request-blob`
  line, which the core already ignores.
- The cause is the app's per-session cache (`SessionCache` in `AgentsModel.kt`): it keeps
  the items it converted on disk and streams only the events after its `lastSeq`, so a
  summary converted by the older app, as a prompt, stays a prompt.
- Fix: the core exports `items_version()` (`conversation::ITEMS_VERSION`, now 2, raised
  whenever an event would become different items); the app stamps its cache with it and
  drops a cache written under another number (or with none), reading the session again from
  its start. Decided without asking: a number raised by hand in the core next to the
  conversion, rather than dropping every cache on each app version, which would not cover a
  debug build at the same version.
- Building the APK waited on the Android SDK, garbage-collected from the store: Google's
  server reset the NDK download, so it was fetched with a resumable curl and added to the
  store under its fixed hash.
- The owner then found the folded summary would not open. Reproduced on the emulator with the
  app's demo fed a recording with a compaction: the summary belongs to the turn before it,
  and a folded turn kept only its last reply and notices in view, so only the "Conversation
  compacted" caption showed, which does not open. A folded turn now keeps the summary in view
  too (`folded()` in `Session.kt`); on the emulator it shows under the caption and opens.
- Surprise: Gradle's file-system watching missed the edit to `Session.kt` twice and called
  `compileDebugKotlin` up to date, so two emulator builds went without it; `--no-watch-fs` built it.
  The emulator's app data (two scratch hubs whose hub and tokens were gone) was cleared to
  reach the demo.
- The owner confirmed on the phone that the summary folds and opens.
