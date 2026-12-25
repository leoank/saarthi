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
- **The 91 prompts typed while Claude worked are in no line that saarthi reads.** They are in no talk, search or count.
- A session whose turn is over is ready, though three agents work in it and will wake it.

## Decision
**1. Who said it is on the item.** A new role, `MESSAGE`, for what was sent to the model and by no person; `USER` is a person's
prompt and nothing else, so that nobody who counts, lists or jumps by prompts can take one for the other.

```proto
message Item {                 // as in ADR-0101, but `peer` becomes
  Message message = 6;         // what a MESSAGE is
  bool joined = 7;             // it came during a turn, which it is part of
}
message Message {
  From from = 1;               // AGENT, PARENT (to an agent), SESSION (another session)
  string agent = 2;            // which agent, when from or to one
  bool report = 3;             // its last word on what it was asked
}
```

One that a call sent has the call's id, so that what the call returned is of the same item.

Claude Code says who in `origin`. Without one it is a person's, as the prompts of a session that a node drives have none, unless
its opening is one of the old sentences. One that says a person's is theirs whatever is in it: they quote notifications and messages. What the hub sent itself to a session at a terminal stays a person's (ADR-0101); it comes as a
SESSION's, as no agent's name is on it.

**A prompt that joins a running turn is part of that turn.** It is read from its attachment, `joined`. Claude Code begins no turn with
it, so nothing here does: one turn in the statistics, with the time and tokens of the whole, one fold in the talk, with the prompt in
view inside it, and one end to wait for. It is a prompt in the talk, on the map of prompts and in search. A message that joins one is
the same.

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
- **Each record says its part, and the hub puts them together.** The files are read one beside the other, so a call, its result, an agent's
  own lines and the small file come in any order, and some name the agent only by the call. The hub keeps the latest of each kind of word
  and works the agent out from those: the order cannot change what it comes to, nor a reindex. The harness needs no state for it.
- A `Stop` hook's list of what works (`AtWork`) sets right what the lines leave open: one it leaves out is done, until its own word comes. When the
  session ends, what still worked is `LOST`. Over the 138 agents of the experiment, two were left open by the lines alone.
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
| the notification of a finished turn | waits until nobody works, and counts its minute from what was asked: see below |
| keep-awake | holds. At a terminal it does already, as Claude Code calls itself busy |
| statistics | turns are a person's prompts, as before. One that an agent's report began is counted apart, as another session's |
| background tasks | shells alone |

**An agent that says nothing for long is not waited for.** Its end can be lost, and then the push would be held back and the
machine kept awake until the session ends. Over 140 agents and 50,948 silences between two of their lines, the longest was
7.1 minutes with no call open. In one it can be long: 6.5 minutes in an agent, 54 in a session's own thread, a build in one `Bash`
call, which an agent can make as well. One that waited for its own background work was silent for 51 minutes at most. So:

- after **20 minutes** of silence, near three times the longest, when what it did last was not a call;
- after **two hours**, twice the longest, when it was a call, which may still run, or when it waits for its own background work.
  One that waits for an agent it started is as silent as that one is.

Then it holds back no push and is in no count, and a client says *not heard of*, never *done*: nobody knows. The hub decides it and says
so when it comes to that, as nothing else happens then; the agent's next word takes it back. The node cannot tell an open call, so for
keep-awake it is two hours for all: a session whose agents were at work when its last turn ended, and of which no file was written since,
keeps the machine awake no more, even if its terminal calls itself busy. From the next turn's start on, the turn alone counts.

Only what the hub could have heard is silence. While a node is not linked, its agents are not silent, whatever the hub did not hear
of them; and when it links again silence counts from the later of the agent's last word and the moment the node's backlog was taken in,
which is moved on by every event that comes a minute or more after it was said. That a hook lists an agent is a word of it.

The hub looks every ten seconds, and keeps of each agent that it has been silent for long (`agents.silent_ms`). From that look on it stays
silent until its next word: that the node is away afterwards, or that the hub starts anew, takes nothing back. An outage before that look
does: silence is then counted anew from its end.

**A person is told once that what they asked is done.** What was asked is a person's prompt, another session's message, or what a shell's
end began of itself: each is a cause, from when it came. A prompt or message that joins a turn is one too. A shell line of the person's
(`! ls`) is none. A turn is an agent's only when an agent's end or report is the first thing in it. It is no cause: it goes on with what
was asked before, and if all of that was told of, there is nothing to tell. An agent that is done later in a turn changes nothing about it.

There is one word for all that is open together, counted from the earliest cause that is not settled. A cause is settled when it was
told of, or when nobody works on it any more and there is nothing to tell: its turn ended short, or in an error that was told of
before, or a person stopped the last turn. If agents work on after a person stopped a turn it stays open, and how the last turn before their end ended decides. So a word said shortly before long work is done does
not start its minute again, and what was over in a few seconds is not counted into a later turn.

**An error is told of however soon it comes** (the owner, 2026-12-25; before, one that no agent was waited for was not told of): nobody expects it, so a
turn that fails within the minute counts too. The same error that fails turn after turn, as a limit does, is one thing until a turn of the
session is done: told by its words without the request's name, over an interrupt and over the session's end and its resume. What Claude Code
tries again by itself ends no turn, so it is no error unless it gives up. A person's interrupt never is one.

The hub keeps that account with the session (`sessions.work`) and moves it on with each event as it is stored, in their order. So it is
the same whether they come one by one or after an outage, and a hub that starts anew goes on where it was. A session that waits is
marked in the database and looked at every ten seconds, as only time may change something. A look that fails is logged, and the next one
looks again.

| | the push |
|---|---|
| a turn runs, or nothing was asked that is not settled | none: its end is looked at |
| the session ended, or was killed, whether or not it is gone on with | none, and the account is empty: that is told of by itself |
| an agent works, and is not called silent | waits, however the turn ended |
| a person stopped the turn, or it was killed | none; settled |
| the last agent was done, or fell silent, less than 10 s ago | waits: its notification may begin a turn |
| the node is not linked | no other agent falls silent, and one that is stays so; what was over before is told of |
| it was over more than a minute ago, and the last of the node's backlog came less than 10 s ago | waits: more may be on its way |
| it ended in an error, however soon | *turn failed*, with the API's words |
| it ended in the error that failed the last one too, and nothing in the session worked since | none; settled: that was told of |
| from the earliest cause to the turn's end, or to when the last agent was done if agents were waited for, is less than a minute | none; settled |
| the turn is done | *turn finished* |
| several things were over while the hub did not hear | one word, of the last |

`finished.rs` has a test for the rules of the account and `quiet_push.rs` for what is sent. `told_once.rs` makes up stories at random, of
prompts, words that join, shells, agents, errors, kills and outages, and compares what is told with what these rules say of what truly
happened.

**An agent is a session's own** when something of its own was read there: a line, or the file about it; or when a hook lists it. A fork made
at a terminal has the lines that started its parent's agents, under its own name, and nothing else of them ([[RUN-20261225-ba4n8y]]).

**6. What is stored.** `reindex` makes all of it from the lines and attachments that are kept: messages, prompts that were lost, agents and
their ends, at the seqs those lines have. What it cannot make: who an agent started in the foreground by another was, for a session whose
file is gone. A thinned session keeps its counts as they are. A client that kept items of the reading before is sent the page anew (ADR-0101).
The node sends the small files of the sessions it knows, those that ended too, once, after the upgrade; one that the hub never took is
owed like a line.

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
