# Changing to 0.33

From 0.32 to 0.33 nothing has to be moved by hand, and the hub's record keeps its form. The order is the same as [before](to-0.31.md#the-change): **the hub first**, then the machines one by one, then the command line and the app. Here the order matters: a hub
of 0.32 does not know the rights that a command now takes, and a node of 0.32 still gives Pi's commands to the model as words. Nothing breaks meanwhile.

## If your hub has a policies file of its own

There is a new right, `ActAsPerson`: [what acts as the person themselves](hub.md) is taken from the person alone whose session it is. With the built-in policies there is nothing to do. With a `--policies` file, take over what `saarthi ctl policies --full` says of
`ActAsPerson`; until then admins keep it on everybody's sessions, and members lack it on their own.

## What you will notice

- **[Slash commands](../using/sessions.md#slash-commands) work in sessions that a client started.** With Pi, `/compact`, `/model` and `/thinking` do what they say; what works only at Pi's own terminal is refused with the reason. With Claude Code the answer of a
  command is shown, and `saarthi send --wait` ends.
- **A menu at `/`**, in the app and in `saarthi tui`, with the commands that the session takes. It wants the hub and the machine to be of 0.33. A session under `saarthi run` has it once it is started anew, with the command line of 0.33; one that was started without `saarthi run` has none.
- **Some prompts are taken from the session's person alone**: under `saarthi run` those that begin with `!`, and there and elsewhere commands such as `/config`. Whoever else may prompt the session is told so.
- **A prompt for a session under `saarthi run` is typed as text and as no keys**: a tab comes as four spaces, and one with control characters is refused.
- **A template or a skill of Pi's stands in the conversation as you typed it.** What was sent before keeps the text that it stood for.
- **In `saarthi tui`, Ctrl-V opens the message under the cursor in your editor**, to read it or to copy a part. The lines that one could pick there before are gone.
- **The app moves otherwise**: what one touches can be turned at any moment and goes on from where it is.

## Back to 0.32

By the old programs alone, in any order. A policies file that names `ActAsPerson` has to lose those rules first, as a hub of 0.32 does not know the right and does not start with it. <!-- tried with the released 0.32.2 -->
