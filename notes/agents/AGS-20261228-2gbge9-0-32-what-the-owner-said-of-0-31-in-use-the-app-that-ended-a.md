---
id: AGS-20261228-2gbge9
type: agent_session
schema_version: 1
title: "0.32: what the owner said of 0.31 in use, the app that ended at a start, and what made it stutter"
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-28T02:17+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-28
author: agent:claude
---

## Task

The coordinator's, for the owner: mend and draw what they said after 0.31 in use (`docs/design/history.md`, *After 0.31 in use*), then what stopped the trial of the new design on their phone: the app ended at the start of a session, it stuttered, and
something looked torn as the machines came.

## What happened

- **The crash at a start.** `spawn` had 12 arguments with its handle. On arm64 JNA's libffi reserves the room for what does not fit into registers without the copies of what is passed by value, so one argument lies over another. Every start from
  0.31.0's app ended it; 0.30.x had 9, which just fit. They are one record now, and the build refuses a call with more than 8.
- **The crash of a scrolled talk.** A turn's line, a sticky header, drew nothing while its row was not known; scrolled to the end over it the list threw. Seen only by taking the row away by hand.
- **How it went out.** No start had been tried with the build. `android/trial.py` does a day's calls in the APK itself, and `docs/releasing.md` asks for it.
- **A refusal nobody saw.** What the hub answers lay under the open sheet.
- **The stutter and the tearing**, measured on the emulator (its GPU is the Mac's), eight machines, three times each movement, the fourteenth build beside the fifteenth's code, both as `adb` leaves them and then compiled by their own profile. In
  ms: the worst frame's work on the app's thread, and what half of the frames took to draw.

  | | 14, not compiled | 15, not compiled | 14, compiled | 15, compiled |
  |---|--:|--:|--:|--:|
  | first look at the machines, worst | 95 | 86 | 78 | 44 |
  | the machines again, worst | 55 | 53 | 48 | 29 |
  | the machines scrolled, half | 8.4 | 2.3 | 9.5 | 2.2 |
  | frames of that over 8.3 ms | 76 of 123 | 3 of 124 | 118 of 126 | 4 of 123 |

  Each animal's tone is up to two thousand dots, cut by its outline, and all were drawn anew in every frame, as were the borders' two hundred paths. What looked torn was not seen as such on the film: no frame had two pages, none, or a chart of
  another size. But the numbers and lines of the machines changed in frames of their own while the page's light still moved, and most of those frames were late.
- **What is left**: the first frame of a page is still 25 to 45 ms of composing, compiled. On the owner's phone nothing was measured after the mend yet.
- **Then built**, as the owner chose from the drawings: the earlier sessions, a list and a page for each background shell, three colours for the parts of code; and beside that tables, the models that belong to a machine, an agent and an account, and that a model does
  not answer. What an agent stood in for: Claude Code (a script of ours), and the server behind Pi. Pi itself was real and got no prompt.
- **Not known yet**: how any of it runs on the owner's phone since the fourteenth build, and whether what looked torn is gone for their eye.

### 2026-12-28, the motion again, for the seventeenth build

- **The owner** on the sixteenth: it still stutters, most between agents and machines, and going quickly to and fro between a sheet and the prompt stutters as well. Their phone's own frames were read for it (60 a second, saving power).
- **Measured otherwise**: an emulator does not say how long a frame takes on a phone, but how much it computes. So the processor's time on the app's thread was counted for each frame and taken three times. By that the change of tab came near the phone's own numbers.
- **Found**: two parts of what is around the pages were another object each time (`LocalFoot`, the pages' own content), so that Compose made every page anew whenever something around it changed, as the news of the hub does too. A page behind another was thrown away. A sheet
  drew the shade over the whole pane for its first frames, which looked like a flash.

  | Worst frame of a movement, a third of the emulator's speed, ms | dusk 16 | now |
  |---|--:|--:|
  | agents to machines and back, the first time | 106 | 13 to 24 |
  | the same, later | 63 | 10 to 24 |
  | ten times to and fro, 80 ms each | 63 | 9 to 14 |
  | a session opened: one with a dozen tables | 82 | 28 to 33, the first time 38 to 54 |
  | a session opened: code and text | not measured | 12 to 18, the first time 21 to 30 |
  | back from it | 67 | 12 to 24 |
  | a sheet over a session | not measured | 9 to 14 |
  | the new session's form | 60 | 9 to 17 |
  | frames in a second at rest, with wheels | 60 | 20 |

  The ranges are of several runs: the same build differs by some milliseconds from one to the next.
- **Turned on the way** at 40, 65 and 90 hundredths of the way between tabs, elsewhere where the touch happened to meet it, and ten times to and fro at 80 ms: in no frame the place or the speed changed by more than the spring gives. The unit test turns at 20, 50 and 80.
- **What is left**: a frame over 16 ms now and then as one goes back from a session, and where one message holds a dozen tables; and the drawing thread, which on the emulator is the host's and says little of a phone. The sheets that are made ahead take one frame of some 30 to 45 ms each, about two seconds after a session was opened, while nothing moves but the wheels.
- **Not known yet**: how it runs on the owner's phone.
- **Folding.** A look at the wide screen before handing it over ended the app: any sheet of a page did, up as the phone was unfolded, since 0.32.0 and not in 0.31.1. The sheets are made by themselves now, and the trial folds. Two hubs of one name ended it too, where the search of
  the settings was opened, and in this build at its start, as that is made ahead.
