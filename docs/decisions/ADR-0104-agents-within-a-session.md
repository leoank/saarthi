# ADR-0104: Agents within a session are facts, a line says who sent it, and a session is not ready while they work

Status: proposed
Date: 2026-12-25
Amends: ADR-0101, ADR-0088, ADR-0103

## Context
The owner found that agents and their messages are not told properly. [[EXP-20261225-8eskt4]] read what Claude Code writes of
them, over 113 sessions and 138 agents, and drove sessions with agents of each kind. Today:

- An agent's items carry its id and nothing says what it is: no list, no state, no way into its conversation. The task list
  calls it a shell.
- An agent's report is drawn as a prompt of another session's; a notification as "a background task finished".
- **89 of 91 prompts typed while Claude worked are in no line that saarthi reads.** They are in no talk, search or count.
- A session whose turn is over is ready, though three agents work in it and will wake it.

## Decision
**1. Who said it is on the item.** A new role, `MESSAGE`, for what was sent to the model and by no person; `USER` is a person's
prompt and nothing else, so that nobody who counts, lists or jumps by prompts can take one for the other.

```proto
message Item {                 // as in ADR-0101, but `peer` becomes
  Message message = 6;         // what a MESSAGE is
}
message Message {
  From from = 1;               // AGENT, PARENT (to an agent), SESSION (another session), HARNESS (it goes on by itself)
  string agent = 2;            // which agent, when from or to one
  bool report = 3;             // its last word on what it was asked
  string call = 4;             // the call that sent it, which is then drawn as this
}
```

Claude Code says who in `origin`. Without one it is a person's, as the prompts of a session that a node drives have none, unless
its opening is one of the old sentences. A prompt that joins a running turn is read from its attachment. What the hub sent itself to a
session at a terminal stays a person's (ADR-0101).

**2. An agent is a fact**, an upsert by its id as the others are.

```proto
message Agent {
  string id = 1;
  string name = 2;             // what it was asked for, in a few words
  string type = 3;             // `general-purpose`, `Explore`, as the harness calls it
  string model = 4;
  string parent = 5;           // the agent that started it; empty for the session
  string call = 6;             // the item that started it
  AgentState state = 7;        // WORKING, WAITING (on its own), DONE, FAILED, LIMIT, STOPPED, LOST (its session ended first)
  string error = 8;            // the API's words
  int64 since_ms = 9;          // when it came into this state
}
```

- It is read from the lines: the call and its result (id, name, type, model), a message that wakes it, the notification that
  says its end, its own file's last line for a limit. An agent's file has a small one beside it that says who it is and which call started it.
  That goes to the hub as **a record of its own kind**, since an agent that another started in the foreground is named nowhere
  else, and a reindex has only records.
- A hook's or the stream's list of what works sets right what the lines leave open. When the process is gone, what still worked is `LOST`.
- What it did last, its steps and its tokens are derived by the hub from the agent's own items and usage: `Usage.subagent`
  becomes `Usage.agent`, its id.
- `Item.parent` is the agent's bare id.

**3. An agent has a conversation of its own.** `StreamSession` takes an `agent`: its items alone, paged and live as the session's are.
Without one, a session's stream no longer has its agents' items, only their facts. So a page of 200 lines is 200 lines of the talk and
not of three agents at once, and a phone is not sent steps that nobody opened.

**4. In the talk** a start, a message to an agent, one from it and its report are each an item, with the agent's fact beside
them. A notification is a fact, and no item: its state shows where the agent is drawn. One without a report by message has the report
in it, and that becomes the `MESSAGE`. Nothing is said twice, by construction: which agents have reported since they were last
woken is kept while reading, in the lines' order.

**5. Ready means that nobody works.** `Session.agents` lists those at work, for its card. A session whose turn is over while
agents work is *agents at work*: it takes a prompt, and is listed with the working ones.

| | while agents work after the turn |
|---|---|
| a prompt, a resume, a fork | as today; a fork has none of the agents |
| `AwaitTurn`, `Wait` | end at the turn, as today, and say how many still work: their end begins another turn |
| the notification of a finished turn | waits: it is sent for the turn that ends with nobody at work, and counts its minute from the person's prompt |
| keep-awake | holds. At a terminal it does already, as Claude Code calls itself busy |
| statistics | turns are a person's prompts, as before. Prompts typed during a turn now count: some 4% more |
| background tasks | shells alone |

**6. What is stored.** `reindex` makes all of it from the lines and attachments that are kept: messages, prompts that were lost, agents and
their ends, at the seqs those lines have. What it cannot make: who an agent started in the foreground by another was, for a session whose
file is gone. A thinned session keeps its counts as they are. A client that kept items of the reading before is sent the page anew (ADR-0101).
The node sends the small files of the sessions it still has, once, after the upgrade.

**Another harness.** Nothing here is Claude Code's but where it is read. One whose agents are sessions of their own gives the fact with a session's
id; one that has none gives none, and no client shows a list. `Caps.agents` says whether a client may expect them.

## Alternatives considered
- **An agent as a session**, with `parent`: it would open, list and search with no new code. But it cannot be prompted, resumed or
  killed by itself, has no directory or account, and 138 of them would stand among 113 sessions.
- **`peer` widened to an enum on a USER item**: less to change, and every reader has to look; the two that forgot are how a
  report came to be a prompt.
- **Agents' items left in the session's stream**: what is there now. In one session here its agents have
  seven times the talk's lines, in all of rogue's a third, and a page holds what is not shown.
- **Steps and tokens in the fact**: sent again at each step. The hub has the items and can say it.
- **The waiting turn as not over**: `Wait` would return what most callers want, and a prompt could not be sent meanwhile, though
  Claude Code takes one.

## Consequences
- `event.v2` changes before it was ever deployed, so no reader of the old shape is out there; `migrate-v1` writes the new one.
- ADR-0103's `Session`, `EventsRequest` and `WaitResponse` gain `agents`, `agent` and `agents`; its state `BUSY` stays for a turn, and *agents at work* is
  IDLE with agents.
- A turn that a notification began has no prompt, as a peer's: it ends and is waited for like any other.
- An agent's text is searchable no more than before: search is of the talk.
- Agents that a person names and that talk to each other were not seen; `Message` can carry them.
