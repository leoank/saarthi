"""Counts what a touch makes anew, in a build that names what Compose makes (the dusk one) on an emulator: to and fro between two tabs,
between a session and each of its sheets, and the menu at a slash up and down. What was there before is only laid elsewhere (ADR-0118): no page, sheet, list or row may
be made or measured again. It counts and takes no time, so it says the same on every processor.

    python3 android/counts.py <package> --session <title> --sheet <line> --sheet <line>

`ADB` is the adb to call ("adb -s emulator-5554"). The app has joined a hub with a few machines and that session, and is on its first tab.
"""
import argparse, os, re, shlex, subprocess, sys, time
from collections import Counter

a = argparse.ArgumentParser()
a.add_argument("package")
a.add_argument("--session", required=True)
a.add_argument("--sheet", action="append", default=[], help="how a line of that session begins that opens a sheet, its agents' or its shells'; again for each")
A = a.parse_args()

# What must not be made anew by a touch, and how much of the rest may: the tabs' four words, the edge over them, and what asks which one is up.
KEPT = re.compile(r"measured page|\w+(Screen|Sheet|List|Row|Form)|Conversation|AgentLine|Act|Pick|Head")
TAB, SHEET, FORM = 50, 20, 30
# The menu's lines are made as they come, five of them; its going makes none.
MENU, GOES = 120, 40
# Lines of text that are measured: one of the clock over the prompt. A form has the keyboard with it, and less height in each frame of that.
LINES = 4
OURS = re.compile(r"([A-Za-z]\w*)(?:\.\w+|\.<anonymous>)* \(\w+\.kt:\d+\)")


def shell(what):
    return subprocess.run([*shlex.split(os.environ.get("ADB", "adb")), "shell", what], capture_output=True, text=True).stdout


def at(word):
    for _ in range(8):
        shell("uiautomator dump /sdcard/counts.xml")
        for node in re.findall(r"<node [^>]*>", shell("cat /sdcard/counts.xml")):
            if any(w.startswith(word) for w in re.findall(r'(?:text|content-desc)="([^"]+)"', node)):
                x, y, x2, y2 = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node).groups())
                return (x + x2) // 2, (y + y2) // 2
        time.sleep(1)
    sys.exit(f"FAILED: {word!r} is not there")


def box():
    """Where one writes, if nothing is written there."""
    shell("uiautomator dump /sdcard/counts.xml")
    for node in re.findall(r"<node [^>]*>", shell("cat /sdcard/counts.xml")):
        if "EditText" in node and ' text=""' in node:
            x, y, x2, y2 = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node).groups())
            return (x + x2) // 2, (y + y2) // 2
    print("     a slash: something is on the line, or there is none")


def made(touch):
    """What is made and measured in the 0.7 s after the finger was there, by name."""
    pid = shell("pidof " + A.package).strip()
    trace = shell(f"(sleep .5; {touch}) & atrace -b 32768 -t 2 -a {A.package} view input")
    since, count = None, Counter()
    for line in trace.splitlines():
        if since is not None and re.search(rf"C\|{pid}\|(leaf|sheet|area|menu)\|", line):
            count["moved"] += 1  # where what the touch moves is, in each frame
        m = re.search(r"-(\d+)\s.*?([\d.]+): tracing_mark_write: B\|(\d+)\|(.*)", line)
        if not m or m[1] != pid:
            continue
        now, name = float(m[2]), m[4]
        if since is None and name.startswith("deliverInputEvent"):
            since = now
        if since is None or now > since + 0.7:
            continue
        part = OURS.match(name)
        if name.startswith("saarthi: page of"):
            count["measured page"] += 1
        elif name == "saarthi: lines":
            count["measured"] += 1
        elif part and not name.startswith("androidx"):
            count[part[1]] += 1
    return count


def way(name, there, back, most, most_lines=LINES, most_back=None):
    """To and fro three times: the least of each, as news may come in between that has to be shown."""
    for word, touch in ((name, there), (name + ", back", back)):
        ways[word] = []
    for _ in range(3):
        for word, touch in ((name, there), (name + ", back", back)):
            ways[word].append(made(touch))
            time.sleep(0.8)
    for word in (name, name + ", back"):
        every = set().union(*ways[word])
        least = {k: min(c[k] for c in ways[word]) for k in every}
        lines, moved = least.pop("measured", 0), least.pop("moved", 0)
        kept = {k: n for k, n in least.items() if n and KEPT.fullmatch(k)}
        total = sum(least.values())
        ok = moved > 3 and not kept and total <= (most_back or most if word != name else most) and lines <= most_lines
        print("ok  " if ok else "FAIL", f"{word}: {total} made, {lines} lines measured", kept or "", "" if moved > 3 else "but nothing moved", "" if ok else sorted(least.items(), key=lambda x: -x[1])[:12], flush=True)
        failed.append(not ok)


ways, failed = {}, []
tap = lambda p: "input tap %d %d" % p
shell(f"am force-stop {A.package}; am start -n {A.package}/me.leoank.saarthi.MainActivity")
time.sleep(16)  # until all is made ahead that will be
way("a tab", tap(at("machines")), tap(at("agents")), TAB)
way("a form", tap(at("new session")), "input tap 540 200", FORM, 20)
shell(tap(at(A.session)))
time.sleep(14)
for word in (*A.sheet, "Model:", "Permission mode"):
    way(word, tap(at(word)), "input tap 540 200", SHEET)
way("its menu", "input tap 400 200", "input tap 540 160", SHEET)
# The commands: a letter is typed with it, and so the line one writes on is made and measured.
where = box()
if where:
    shell(tap(where))
    time.sleep(2)
    way("a slash", "input keyevent 76", "input keyevent 67", MENU, 12, GOES)
sys.exit(1 if any(failed) else 0)
