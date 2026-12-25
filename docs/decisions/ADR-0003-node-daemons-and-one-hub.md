# ADR-0003: One daemon per node keeps an outbound link to one hub on the tailnet; clients talk only to the hub

Status: accepted; amended by ADR-0080
Date: 2026-10-16

Note, 2026-12-24: since ADR-0080 a machine may hold more nodes than its one daemon, as an
app can embed a node of its own. The rest stands: each node keeps one outbound link to one
hub, and clients see only the hub.

## Context
Topology (question 3, the owner's answer in `../architecture-questions.md`). The hub could live on a home server, a VPS or a machine on the
tailnet.

## Decision
A small Rust daemon per machine collects hooks, transcripts and health and holds one
outbound stream to the hub; the hub runs on a machine on the owner's tailnet; clients see the
hub's view across nodes, never a node directly.

## Consequences
Nodes need no inbound port; the hub is the single place for records, pending requests and
secrets.
