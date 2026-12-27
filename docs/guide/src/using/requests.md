# Permissions and questions

## Permission dialogs

When Claude Code is about to show a permission dialog ("Allow Bash: `rm -rf build`?"),
its hook asks the daemon first and waits. The daemon holds the request, the hub shows it
on the phone and sends a push, and the dialog appears in the terminal at the same time.

From the phone, in the session over its prompt, from the count beside *agents* in another tab, or in the
notification:

- **Allow**: Claude runs the tool. The terminal shows the dialog was answered by the hook.
- **Deny**: a tap asks for a reason, which you may leave out. Claude sees the reason and can try another way.

A tool of an MCP server is asked for by its whole name, `mcp__saarthi__send`, so that you see whose it is. A hub
of 0.30 does not say whose: the app and the terminal then say *send, of a server that this hub does not name*.

From the terminal: press any key, and for a session under `saarthi run` the daemon lets go
of the request at once, so the dialog behaves exactly as without saarthi. For a plain
`claude` session the key press is queued by Claude Code until the hold ends.

If nobody answers, the request falls through to the terminal's dialog after the hold:

| Session | Hold |
|---|---|
| plain `claude` | 2 minutes (`--hold-secs`) |
| under `saarthi run` | until a key press, at most 9 minutes (`--wrapped-hold-secs`) |
| either, with the hub out of reach | 10 seconds from when the daemon finds the hub gone, then none until it is back |

A hub that stops is found gone at once. One that vanishes, as when the network drops or its
machine loses power, takes up to 25 seconds more to notice. A request made while the hub was
away and still held when it is back sends its push then.

The request then disappears from the phone and the terminal works as usual. Nothing is
ever decided for you.

## On the phone

In a session one request is shown at a time, the oldest first, and *and 2 more wait* goes to the next.
What is asked scrolls when it is long; *allow* and *deny* stay in sight, with the keyboard up and with
large letters too. Once you have answered, the other answers step back and it says *taken*, until the hub has closed it; if it did not get through
it is there again with the reason. What has just come under your finger takes no touch for a moment, so
that a second tap does not allow the next request unread. What you have chosen or written for a
request stays with it while you look elsewhere, when you fold the phone, and when Android ends the app meanwhile.

You can feel what you send: a light tick when you allow, answer or send a prompt, two knocks when you deny. That follows Android's own setting for
touch feedback, as every movement in the app follows *Remove animations*.

You are asked about all that the call is made with. A call that is made outside the agent's own sandbox says so before all else, wherever it is shown. **You
can allow a call only once its end was in view**, in the app and in the terminal UI. *deny* never waits.

- In the app *allow* is dim while there is more, and a line over it says how many lines; a tap on that goes on by a page, and so does scrolling. While you
  write why not, *allow* steps aside.
- In the terminal UI the box says how many lines there are, PgDn goes on, and so does
  Enter: by one page that you saw, however fast the keys come. For a moment after its end came into view a yes does nothing, and a key held down never says it. From the list `a` allows a call that its row has all of, and opens the session of any other; the row says what it has not
  (`Bash, 3 lines`). When another request has just come under the cursor by itself, `a` and `d` do nothing for a moment.

A command has its lines numbered, so that one that is only wrapped is not taken for two; an edit shows the lines it takes out and puts in, a
written file all of it. What the agent says of the call stands under it, as its own words (*Claude: "List what was built"*). A hub of 0.30 does not
tell what is what: every input is then there by its name.

A notification has *Allow* only when its one line is all of the call, and never for a call without its sandbox; else, and on every Android before 12, it has *See all*. On a locked phone *Allow* asks you to unlock it first; *Deny* works as it is. One that has not all of it says so first. What does not show by itself, such as an escape or
a sign that turns the writing round, is written out: `\u{1b}`. `saarthi ctl pending` prints everything.

## Questions

When Claude asks a question with options (its AskUserQuestion tool), the phone shows the
question over the prompt with its answers numbered, and your **own words** as the last of them. For one
question with one answer a tap on it is enough, and on the prompt's line you can type its number, or
anything else. Where you may pick several answers (*pick several* stands over it), choose and tap *answer*.

Several questions are asked one at a time, with the names of all over the one you see: a tick is answered, a dot is open, and
a tap goes to any of them. An answer takes you to the next that is open; where you may pick several, *go on* does. A number you type,
or two for a question with several answers (*1 3*), or your own words, answer the question you see. At the end one page has all the questions with your answers: tap one to change
it, and *answer* sends them. Until then nothing goes to Claude, and what you chose is there when you leave the session and come back, or fold
the phone.

What you began to type before a question came was a prompt: it is sent only after you have been told what
it goes to now. Claude continues with your answer; the terminal never shows the question dialog. Questions are held and fall
through to the terminal exactly like permission dialogs. A question that fell through stays
answerable from the phone and the TUI for a session under `saarthi run`: it says *at
its terminal*, and the node types your answer into Claude Code's
dialog. For another session it says to answer it at its terminal.

An app that started a session may ask you something about it too. Its question looks the same and is answered the
same way, but Claude hears nothing of it; the notification names the app that asks.

## From the command line

`saarthi ls requests` lists what is waiting, and `saarthi allow`, `deny` and `answer` decide it;
see [From a shell](verbs.md#what-waits-for-you).
