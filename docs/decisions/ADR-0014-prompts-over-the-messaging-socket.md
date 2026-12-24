# ADR-0014: Prompts go over Claude Code's messaging socket; interrupts over the PTY

Status: accepted; amended by ADR-0027 and ADR-0034
Date: 2026-10-17

Note, 2026-12-24: a wrapped session's prompt is typed into the PTY since ADR-0027, and a
kill needs no wrapper since ADR-0034. An interrupt of a session at a terminal still does.

## Context
EXP-20261016-rq1405 found Claude Code's cross-session messaging socket: one NDJSON user line from a
same-user process becomes a queued user turn, for sessions started by hand as well. It has
no interrupt. The alternative for prompts was typing them through the wrapper's PTY.

## Decision
Prompts go over the socket; interrupts and kills need the wrapper.

## Consequences
Prompting does not depend on the wrapper. A bypass-mode session holds such prompts for
approval at its terminal (ADR-0022).
