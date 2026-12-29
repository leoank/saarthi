"""Starts sessions as a person does, in a built app on an emulator: what a build must have done before it is handed over
(docs/releasing.md). It taps by the words on the screen and stops at the first step that ends the app or does not come to
its end.

    python3 android/trial.py <package> --machine <name> --other <name> --account <name> --project <name> --profile <name>

`ADB` is the adb to call ("adb -s emulator-5554"). The app has joined a hub that may be written to, with two machines, and
is on its first tab. What asks is played by a stand-in for claude: --asks is a prompt at which it wants to run a command,
--question one at which it asks which of its --answers is right, --shells one at which it leaves commands running, and --command
one of several commands that it says a session takes.

The last steps unfold the phone and fold it again with each sheet up, and while it still moves (`wm size`).
"""
import argparse, os, re, shlex, subprocess, sys, time

a = argparse.ArgumentParser()
a.add_argument("package")
for name in "machine", "other", "account", "project", "profile", "asks", "question", "answer", "shells", "command":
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


last = ""  # where was tapped


def touch(x, y):
    global last
    last = f"input tap {x} {y}"
    adb("shell", last)
    time.sleep(1)


def tap(word, foot=False, **how):
    _, x, y, y2 = find(word, **how)
    touch(x, y2 - 12 if foot else y)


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
    form(), begin("Count the words")
    menu("end the session")
    tap("end it")
    # It is at the head of the earlier ones, the way to which is under the list.
    while not any(s[0] == "find an earlier session" for s in screen()):
        adb("shell", "input swipe 500 1500 500 500 200")
    tap("find an earlier session")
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


def box():
    """What is written on the session's line."""
    adb("shell", "uiautomator dump /sdcard/trial.xml")
    return "".join(re.findall(r'<node [^>]* text="([^"]*)"[^>]*EditText', adb("shell", "cat /sdcard/trial.xml")))


def typing():
    return "mInputShown=true" in adb("shell", "dumpsys input_method")


def expect(what, is_):
    if not is_:
        raise SystemExit(f"FAILED at {step}: {what}, but the line has {box()!r} and there are {[s[0] for s in screen()]}")


def command():
    """The menu at a slash: it narrows, a touch puts one on the line, and what closes it leaves the words and the keyboard."""
    form(), begin("Count the words")  # an empty one could not be forked in the next step
    name = "/" + A.command
    listed = lambda: sum(s[0].startswith("/") and " " not in s[0] and s[0] != box() for s in screen())
    tap("what next?")
    write("/")
    time.sleep(2)
    expect("several commands", listed() > 1 and typing())
    write(A.command[:3])
    tap(name)
    expect("it is on the line", box().strip() == name and typing())
    adb("shell", "input keyevent " + "67 " * (len(name) + 1))  # taken back, from the cursor's place behind it
    time.sleep(0.5)
    expect("it was taken back", not box())
    write("/")
    time.sleep(2)
    adb("shell", "input keyevent 4")
    time.sleep(1)
    expect("back closes the menu alone", box() == "/" and typing() and not listed())
    write("zzz")
    expect("it stays closed", box() == "/zzz" and not listed())
    adb("shell", "input keyevent " + "67 " * 4)
    write("/zzz")
    find("No command has that in its name.")
    adb("shell", "input keyevent " + "67 " * 3)
    time.sleep(1)
    for yes in (True, False) * 3:
        unfold(yes)
        time.sleep(0.5)
    time.sleep(1)
    expect("it is there after folding", listed() > 1)
    adb("shell", "input keyevent 4")


def allow():
    form(), begin(A.asks, then="allow")
    tap("allow")
    find("what next?", wait=15)


def answer():
    form(), begin(A.question, then=A.answer)
    tap(A.answer)
    find("what next?", wait=15)


def unfold(yes):
    adb("shell", "wm size 2000x2100" if yes else "wm size reset")


def there(word):
    return any(x[0].startswith(word) for x in screen())


def folds(name, raise_, word, one=True):
    """Unfolds and folds the phone with what [raise_] brings up, which says [word]; then as it goes down and as it comes up, and ten times
    quickly. It takes [one] touch, or it is not caught as it comes up."""
    print("     ", name, flush=True)
    raise_()
    how = last
    for yes in True, False:
        unfold(yes)
        time.sleep(1.5)
        find(word, wait=8, begins=True)
    for _ in range(3):
        for act in ("input keyevent 4", how) if one else ("input keyevent 4",):
            adb("shell", act + "; sleep .05; wm size 2000x2100; sleep .5; wm size reset; sleep .7")
            if not pid():
                return
        if not there(word):  # the touch met it elsewhere
            raise_()
    adb("shell", "for i in 1 2 3 4 5 6 7 8 9 10; do wm size 2000x2100; sleep .12; wm size reset; sleep .12; done")
    time.sleep(2)
    find(word, wait=8, begins=True)
    while there(word):
        adb("shell", "input keyevent 4")
        time.sleep(1)


def begins(word):
    return lambda: tap(word, begins=True)


def folding():
    form()
    adb("shell", "input keyevent 4")
    time.sleep(1)

    def new():
        tap("new session")
        adb("shell", "input keyevent 111")  # the keyboard
        time.sleep(0.5)

    while not there("all "):  # the list is where it was left
        adb("shell", "input swipe 500 700 500 1700 200")
    folds("the filters", begins("all "), "which sessions")
    folds("the form", new, "your prompt")
    new()
    # A choice goes with the form's place on the screen and does not stay; the app and the form do.
    for row in "machine", "folder", "project", "account", "as set there", "model":
        if not there(row):
            continue
        print("       its", row, flush=True)
        for wait in 1, 1, 0.05, 0.1:
            _, x, y, _ = find(row)
            adb("shell", f"input tap {x} {y}; sleep {wait}; wm size 2000x2100; sleep .5; wm size reset; sleep 1")
            if not pid():
                return
            if there("machine"):
                continue
            adb("shell", "input keyevent 4")  # it was still up
            time.sleep(1)
            if not there("machine"):
                new()
    begin(A.asks or "Count the words", then="allow" if A.asks else "what next?")
    print("      a request that waits, and the keyboard", flush=True)
    if A.asks:
        for yes in (True, False) * 5:
            unfold(yes)
            time.sleep(0.4)
        tap("allow")
        find("what next?", wait=15)
    tap("what next?")
    for yes in (True, False) * 5:
        unfold(yes)
        time.sleep(0.4)
    adb("shell", "input keyevent 111")
    time.sleep(1)
    folds("a session's menu", lambda: touch(300, 230), "about this session")
    folds("its mode", begins("Permission mode"), "permission mode")
    folds("its model", begins("Model:"), "effort")
    trust = next((x[0] for x in screen() if "settings are left out" in x[0]), "")
    if trust:
        folds("the trust", lambda: tap(trust), "leave it out")
    folds("what asks first", lambda: menu("end the session"), "end it", one=False)
    if A.shells:
        form(), begin(A.shells)
        time.sleep(3)
        rows = screen()
        at = next(x for x in rows if re.fullmatch(r"(\d+\w ?)+\+\d+", x[0]))  # how long the first runs, and how many more
        up = lambda: touch(400, at[2])
        folds("the shells", up, "background")
        print("      one of them", flush=True)  # unfolded they stand beside the talk, and begin with their list
        up(), touch(400, 560)
        for wait in (1, 1, 0.1, 0.1, 0.1, 0.1, 0.1):
            adb("shell", f"wm size 2000x2100; sleep {wait}; wm size reset; sleep {wait}")
        time.sleep(2)
        screen()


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
STEPS.append(("a message", message))
if A.command:
    STEPS.append(("a slash", command))
STEPS += [("a fork here", lambda: fork(A.machine))]
if A.other:
    STEPS.append(("a fork to the other machine", lambda: fork(A.other)))
STEPS.append(("ended and resumed", end_and_resume))
if A.asks:
    STEPS.append(("allow", allow))
if A.question:
    STEPS.append(("an answer", answer))

STEPS.append(("folded and unfolded", folding))

adb("logcat", "-c", "-b", "crash")
adb("shell", "am force-stop " + A.package)
adb("shell", f"am start -n {A.package}/me.leoank.saarthi.MainActivity")
time.sleep(6)
was = pid()
for step, do in STEPS[next(i for i, s in enumerate(STEPS) if s[0].startswith(A.first)):]:
    try:
        do()
    finally:
        unfold(False)
        now = pid()
        if now != was:
            print(adb("logcat", "-d", "-b", "crash")[:3000])
            sys.exit(f"FAILED at {step}: the app ended")
    print("ok  ", step, flush=True)
