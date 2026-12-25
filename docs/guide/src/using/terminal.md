# The terminal

The app opens a shell on any of your machines whose node offers one: your login shell, in
your home directory, through the hub. Nothing is opened on the machine or the phone, and
no SSH key goes onto the phone. The shell stays on the machine until it exits or you end
it: the phone sleeping, the connection dropping, or the node restarting does not end it,
and you can come back to it from any phone with the app.

## What a machine needs

- The node started with `--terminal`, or `terminal = true;` in the home-manager module.
  It is off by default: anyone holding one of your client tokens gets a shell as you.
- A hub and node at 0.22.0 or later for shells that persist (0.17.0 for a terminal at
  all). With the home-manager module the shell holder runs as a service of its own,
  `saarthi-shells`; a node run by hand starts one itself.

## In the app

*machines* in the tabs at the bottom lists your machines, those that are up first. A row says what
runs on one, its CPU and memory with the CPU's last hour as a line, and either what is wrong (a disk
that is 90% full, a battery under 20%) or the account its sessions start under, whether it is kept
awake and how many shells it keeps; for one that is off, when it was last seen. Tap it for its page:
its [load](health.md), its sessions, its shells and what it runs with, the account and keep-awake,
each changed by a tap. A shell shows what it last set as its title, how many phones are on it or *open
here* when this phone has it, and when it started.
Tapping a shell opens it with its screen as it is. *new shell*, the line over the tabs in *machines*
and on a machine's page, rises to a sheet with the machine to choose, the shells that run there
already and *open it*, which starts one at the size of the screen. Turning
the phone or opening the keyboard resizes it, and full-screen programs such as `top` or an
editor redraw to fit.

Type with the phone's keyboard. The key bar above it has the keys a phone keyboard lacks:
at first Esc, Tab, Ctrl, the arrows and ^C. Ctrl and Alt are held for the next key: tap
Ctrl, then a letter, for that control key (Ctrl, then `d`, sends end-of-file), or Alt, then
a key, for that key with Alt (Alt, then `b`, goes back a word in most shells). Tap the
screen to bring the keyboard back.

*keys over the keyboard*, behind the shell's title or in the settings under *machines*, changes the bar:
move a key along it or take it out, add keys it does not have yet (Shift-Tab, Alt, ^D, ^Z, ^L, ^R, Enter, Home, End, Page up and down,
Delete, and `|`, `~`, `/`, `-`), or have them *as they were at first*. The bar is kept on the
phone, the same for every machine.

When the connection drops, a line under the title says *reconnecting* and the app attaches again by
itself, at once when the hub is back and otherwise every few seconds, up to half a
minute apart; what you type meanwhile is sent once it is back. The screen comes back as
the shell left it, full-screen programs too, with 10,000 lines of scrollback kept on the
machine. Two phones can be on one shell at once and see the same.

A tap on the shell's title shows what can be done with it: *leave it* closes it here and lets it run, *end
it* ends it, as does the cross beside it on its machine's page. It asks first; the shell is killed with whatever runs in it, for every
phone on it. When a shell exits, a line says why, with *open another in its place*. The way back leaves it open here.

## What it does not do yet

- No text selection on the phone.
- A machine's reboot ends its shells, as does stopping the shell holder.
- With two phones on one shell, both answer a program's terminal queries.
- The hub sees every key and every byte of output, as it sees your sessions.
