# Permissions and questions

## Permission dialogs

When Claude Code is about to show a permission dialog ("Allow Bash: `rm -rf build`?"),
its hook asks the daemon first and waits. The daemon holds the request, the hub shows it
on the phone and sends a push, and the dialog appears in the terminal at the same time.

From the phone, in the session over its prompt, from the count beside *agents* in another tab, or in the
notification:

- **Allow**: Claude runs the tool. The terminal shows the dialog was answered by the hook.
- **Deny**: a tap asks for a reason, which you may leave out. Claude sees the reason and can try another way.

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
machine loses power, takes up to 25 seconds more to notice.

The request then disappears from the phone and the terminal works as usual. Nothing is
ever decided for you.

## Questions

When Claude asks a question with options (its AskUserQuestion tool), the phone shows the
question over the prompt with its answers numbered, and your **own words** as the last of them. For one
question with one answer a tap on it is enough, and on the prompt's line you can type its number, or
anything else. With several questions, or where you may pick several answers, choose and tap *answer*.
Claude continues with your answer; the terminal never shows the question dialog. Questions are held and fall
through to the terminal exactly like permission dialogs. A question that fell through stays
answerable from the phone and the TUI for a session under `saarthi run`: it says *at
its terminal*, and the node types your answer into Claude Code's
dialog. For another session it says to answer it at its terminal.

## From the command line

`saarthi ctl pending` lists what is waiting, and `allow`, `deny` and `answer` decide it;
see [saarthi ctl](ctl.md).
