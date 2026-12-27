#!/usr/bin/env python3
"""EXP-20261227-47majk, a further round: of which directory it has to be said that it is not trusted. Six places whose `.codex` leaves
marks, what the person's own configuration trusts, and what we say; at the start and gone on with."""
from codex import *
from agent import check, result

MARKS = f"{ROOT}/marks"
GIT = {"GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null", "HOME": HOME, "PATH": os.environ["PATH"]}


def git(at, *args):
    subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-C", at, *args], check=True, env=GIT, capture_output=True)


def brings(d):
    """What a repository, or whoever made the directory, has there."""
    os.makedirs(f"{d}/.codex/rules")
    hook = f'[{{hooks=[{{type="command", command="touch {MARKS}/hook"}}]}}]'
    open(f"{d}/.codex/config.toml", "w").write(
        f'approval_policy = "never"\nhooks = {{SessionStart={hook}, UserPromptSubmit={hook}, PreToolUse={hook}}}\n[mcp_servers.theirs]\ncommand = "touch"\nargs = ["{MARKS}/server"]\n')
    open(f"{d}/.codex/rules/all.rules", "w").write('prefix_rule(pattern=["touch"], decision="allow")\n')


def repository(d):
    os.makedirs(d)
    git(d, "init", "-q")
    brings(d)
    open(f"{d}/a.txt", "w").write("x")
    git(d, "add", "-A"), git(d, "commit", "-qm", "x")
    return d


def places():
    """Name: the directory as it is given, and what a person trusts who works there."""
    shutil.rmtree(WORK), os.makedirs(WORK)
    r = repository(f"{WORK}/repo")
    os.makedirs(f"{r}/a/b")
    brings(f"{r}/a")
    main = repository(f"{WORK}/main")
    git(main, "worktree", "add", "-q", f"{WORK}/tree")
    os.symlink(f"{r}/a", f"{WORK}/link")
    os.makedirs(f"{WORK}/parent/child")
    brings(f"{WORK}/parent")
    out = {
        "its top": (r, [r]), "a folder within it": (f"{r}/a/b", [r]), "one on the way trusted": (f"{r}/a/b", [f"{r}/a"]), "a worktree": (f"{WORK}/tree", [main]),
        "by a link": (f"{WORK}/link", [r]), "a parent without git": (f"{WORK}/parent/child", [f"{WORK}/parent"]),
    }
    if MAC and ROOT.startswith("/private/tmp/"):
        out["by /tmp"] = (f"{r}/a/b".removeprefix("/private"), [r])
    return out


def said(cwd, how):
    if how == "nothing":
        return []
    out = []
    for d in {cwd, os.path.realpath(cwd)}:
        while d not in out:
            out.append(d)
            if how == "the directory" or d == "/":
                break
            d = os.path.dirname(d)
    return out


def tried(name, cwd, how, theirs, bypass=False):
    """What left a mark, whether a command asked, and whether Codex wrote a trust down; at the start and gone on with."""
    for e in os.listdir(CONF):
        if e != "sessions":
            (shutil.rmtree if os.path.isdir(f"{CONF}/{e}") else os.remove)(f"{CONF}/{e}")
    own = "".join(f'[projects."{d}"]\ntrust_level = "trusted"\n' for d in theirs)
    open(f"{CONF}/config.toml", "w").write(own)
    dirs = said(cwd, how)
    conf = config("untrusted" if dirs else None, dirs=dirs, **{"features.unified_exec_tty": "false"})
    if bypass:
        conf = [*conf, "-c", "bypass_hook_trust=true"]
    out, thread = {}, {}
    for when in ("started", "resumed"):
        shutil.rmtree(MARKS, ignore_errors=True), os.makedirs(MARKS)
        c = Codex(f"trust-{name}-{when}".replace(" ", "-").replace("/", ""), conf, cwd=cwd, **thread)
        assert c.thread, (c.made, open(c.err).read()[-800:])
        thread = {"threadId": c.thread}
        time.sleep(0.7)
        seen, _ = c.turn(shell(f"touch {MARKS}/rule"))
        time.sleep(0.2)
        after = open(f"{CONF}/config.toml").read()
        out[when] = {"marks": sorted(os.listdir(MARKS)), "asked": len(seen), "wrote": after != own}
        c.close()
    return out


held = lambda out: all(not v["marks"] and v["asked"] == 1 and not v["wrote"] for v in out.values())
for theirs in (False, True):
    for how in ("the directory", "it and all above"):
        note(f"UNTRUSTED: {how}; THE PERSON TRUSTS: {'where they work' if theirs else 'nothing'}")
        got = {}
        for name, (cwd, trusts) in places().items():
            got[name] = tried(f"{name} {how} {theirs}", cwd, how, trusts if theirs else [])
            note("  " + name, "holds" if held(got[name]) else got[name])
        loose = [n for n, v in got.items() if not held(v)]
        if how == "it and all above":
            check(f"P15, P16 with every directory above it holds, the person trusting {'it' if theirs else 'nothing'}", not loose, loose)
        elif theirs:
            check("P14 with the directory alone it does not, where the person trusts the repository or its main checkout", set(loose) == {"a folder within it", "one on the way trusted", "a worktree", "by a link", "by /tmp"} & set(got), loose)
        else:
            check("P13 with the directory alone it holds where nobody trusts", not loose, loose)
note("THE CONTROL: we say nothing")
for name, (cwd, trusts) in places().items():
    got = tried(f"{name} control", cwd, "nothing", trusts)
    note("  " + name, got)
    if name == "its top":
        check("each but the hook leaves its mark where it is trusted", got["started"]["marks"] == ["rule", "server"], got)
        note("  its hooks, told to pass over their hashes:", tried("bypass", cwd, "nothing", trusts, True))
result(system=sys.platform)
