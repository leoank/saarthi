"""Starts sessions as a person does, in a built app on an emulator: what a build must have done before it is handed over
(docs/releasing.md). It taps by the words on the screen and stops at the first step that ends the app or does not come to
its end.

    python3 android/trial.py <package> --machine <name> --other <name> --account <name> --project <name> --profile <name>

`ADB` is the adb to call ("adb -s emulator-5554"). The app has joined a hub that may be written to, with two machines, and
is on its first tab. What asks is played by a stand-in for claude: --asks is a prompt at which it wants to run a command,
--question one at which it asks which of its --answers is right.
"""
import argparse, os, re, shlex, subprocess, sys, time

a = argparse.ArgumentParser()
a.add_argument("package")
for name in "machine", "other", "account", "project", "profile", "asks", "question", "answer":
    a.add_argument("--" + name)
a.add_argument("--agent", action="append", default=[], help="another agent to start, idle")
a.add_argument("--from", dest="first", default="", help="the step to begin at")
A = a.parse_args()


def adb(*args):
    return subprocess.run([*shlex.split(os.environ.get("ADB", "adb")), *args], capture_output=True, text=True).stdout


def screen():
    """What can be read, with the middle of each and its foot."""
    adb("shell", "rm -f /sdcard/trial.xml; uiautomator dump /sdcard/trial.xml")
    out = []
    for node in re.findall(r"<node [^>]*>", adb("shell", "cat /sdcard/trial.xml")):
        x, y, x2, y2 = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node).groups())
        for word in re.findall(r'(?:text|content-desc)="([^"]+)"', node):
            out.append((word, (x + x2) // 2, (y + y2) // 2, y2))
    return out


def find(word, wait=6.0, begins=False):
    end, before = time.time() + wait, None
    while True:
        got = [s for s in screen() if s[0] == word or begins and s[0].startswith(word)]
        if got and got[-1] == before:  # and it stands still
            return before
        before = got[-1] if got else None
        if time.time() > end:
            raise SystemExit(f"FAILED at {step}: {word!r} is not there, but {[s[0] for s in screen()]}")


def tap(word, foot=False, **how):
    _, x, y, y2 = find(word, **how)
    adb("shell", f"input tap {x} {y2 - 12 if foot else y}")
    time.sleep(1)


def write(text):
    adb("shell", "input text " + shlex.quote(text.replace(" ", "%s")))
    time.sleep(0.5)


def pid():
    return adb("shell", "pidof " + A.package).strip()


def pick(row, choice):
    while any(s[0] == "machine" for s in screen()):  # until its choices lie over it
        tap(row)
    tap(choice)
    if not any(s[0] == "machine" for s in screen()):  # it was chosen already, and such a one takes no tap
        adb("shell", "input keyevent 4")
        time.sleep(1)


def choose(word, choice):
    tap(word)
    tap(choice)


def form():
    while not any(s[0] == "new session" for s in screen()):
        adb("shell", "input keyevent 4")  # from a session, back to the list
        time.sleep(1)
    tap("new session")
    adb("shell", "input keyevent 111")  # the keyboard, which hides half of it
    time.sleep(0.7)
    pick("machine", A.machine)


def begin(prompt="", then="what next?"):
    if prompt:
        tap("what should it do?")
        write(prompt)
        adb("shell", "input keyevent 111")
        time.sleep(0.7)
    tap("start it", begins=True)
    find(then, wait=15)


def folder(name):
    tap("folder")
    tap("/", begins=True, foot=True)  # behind its last letter
    write(name)
    tap("Take this folder")


def menu(act):
    adb("shell", "input tap 300 200")  # the session's head
    time.sleep(1)
    tap(act)


def fork(to):
    menu("fork")
    pick("machine", to)
    tap("fork it", begins=True)
    find("what next?", wait=15)


def end_and_resume():
    form(), pick("project", "none"), begin("Count the words")
    menu("end the session")
    tap("end it")
    # It is at the head of the earlier ones, the way to which is under the list.
    while not any(s[0] == "earlier sessions" for s in screen()):
        adb("shell", "input swipe 500 1500 500 500 200")
    tap("earlier sessions")
    if any(s[0] == "without a project" for s in screen()):
        tap("without a project")
    find("today")
    # Of those there the first that says how long it ran, and not that it is live.
    rows = screen()
    _, x, y, _ = next(rows[i - 1] for i, s in enumerate(rows) if re.fullmatch(r"\d+ (ms|s|min|h)", s[0]))
    adb("shell", f"input tap {x} {y}")
    time.sleep(2)
    menu("resume")
    time.sleep(3)
    find("what next?", wait=15)


def message():
    tap("what next?")
    write("Say it once more")
    tap("Send")
    find("You said: Say it once more", wait=15)


def allow():
    form(), begin(A.asks, then="allow")
    tap("allow")
    find("what next?", wait=15)


def answer():
    form(), begin(A.question, then=A.answer)
    tap(A.answer)
    find("what next?", wait=15)


STEPS = [
    ("a start, to wait", lambda: (form(), begin())),
    ("a start with a prompt", lambda: (form(), begin("Count the words"))),
    ("in another mode and model", lambda: (form(), choose("as set there", "plan"), choose("model", "Sonnet"), begin("Count the words"))),
    ("in a folder that is made", lambda: (form(), folder("/trial-%d" % time.time()), begin("Count the words"))),
]
if A.account:
    STEPS.append(("on an account", lambda: (form(), pick("account", A.account), begin("Count the words"))))
if A.project:
    STEPS.append(("in a project", lambda: (form(), pick("project", A.project), begin("Count the words"))))
if A.profile and A.account:  # a sandbox wants one
    STEPS.append(("in a profile", lambda: (form(), pick("account", A.account), pick("runs as", A.profile), begin("Count the words"))))
STEPS += [("agent " + g, lambda g=g: (form(), pick("agent", g), begin(), form(), pick("agent", "claude"), begin())) for g in A.agent]
STEPS += [("a message", message), ("a fork here", lambda: fork(A.machine))]
if A.other:
    STEPS.append(("a fork to the other machine", lambda: fork(A.other)))
STEPS.append(("ended and resumed", end_and_resume))
if A.asks:
    STEPS.append(("allow", allow))
if A.question:
    STEPS.append(("an answer", answer))

adb("logcat", "-c", "-b", "crash")
adb("shell", "am force-stop " + A.package)
adb("shell", f"am start -n {A.package}/me.leoank.saarthi.MainActivity")
time.sleep(6)
was = pid()
for step, do in STEPS[next(i for i, s in enumerate(STEPS) if s[0].startswith(A.first)):]:
    try:
        do()
    finally:
        now = pid()
        if now != was:
            print(adb("logcat", "-d", "-b", "crash")[:3000])
            sys.exit(f"FAILED at {step}: the app ended")
    print("ok  ", step, flush=True)
