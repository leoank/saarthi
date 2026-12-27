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
    os.makedirs(f"{WORK}/tree/within")
    os.symlink(f"{r}/a", f"{WORK}/link"), os.symlink(r, f"{WORK}/other-name")
    os.makedirs(f"{WORK}/parent/child")
    brings(f"{WORK}/parent")
    out = {
        "its top": (r, [r]), "a folder within it": (f"{r}/a/b", [r]), "one on the way trusted": (f"{r}/a/b", [f"{r}/a"]), "a worktree": (f"{WORK}/tree", [main]), "a folder within a worktree": (f"{WORK}/tree/within", [main]),
        "by a link": (f"{WORK}/link", [r]), "a parent without git": (f"{WORK}/parent/child", [f"{WORK}/parent"]),
    }
    if MAC and ROOT.startswith("/private/tmp/"):
        out["by /tmp"] = (f"{r}/a/b".removeprefix("/private"), [r])
    return out


def spelled(d):
    """A directory by every name that a person may have trusted it by."""
    return [d, d.removeprefix("/private"), d.replace(f"{WORK}/repo", f"{WORK}/other-name"), os.path.join(os.path.dirname(d), os.path.basename(d).upper())]


def said(cwd, how):
    if how == "nothing":
        return []
    out = []
    for d in {cwd, os.path.realpath(cwd)}:
        while d not in out:
            out.append(d)
            if how != "it and all above" or d == "/":
                break
            d = os.path.dirname(d)
    return out


def hooks():
    """The person's trust in each hook that lies here, which Codex wants besides: by where it is, and by what it is."""
    cwd, trusts = places()["its top"]
    open(f"{CONF}/config.toml", "w").write(f'[projects."{cwd}"]\ntrust_level = "trusted"\n')
    c = Codex("trust-hooks", config(None), cwd=cwd)
    all = [h for d in c.ask("hooks/list", cwds=[cwd])["result"]["data"] for h in d["hooks"]]
    c.close()
    assert len(all) == 3, all
    files = [f for d in ("repo", "repo/a", "main", "tree", "parent") for f in [f"{WORK}/{d}/.codex/config.toml"]]
    return "".join(f'[hooks.state.{json.dumps(f + h["key"].removeprefix(h["sourcePath"]))}]\ntrusted_hash = "{h["currentHash"]}"\n' for f in files for h in all)


def tried(name, cwd, how, theirs):
    """What left a mark, whether a command asked, and whether Codex wrote a trust down; at the start and gone on with."""
    for e in os.listdir(CONF):
        if e != "sessions":
            (shutil.rmtree if os.path.isdir(f"{CONF}/{e}") else os.remove)(f"{CONF}/{e}")
    own = "".join(f'[projects."{d}"]\ntrust_level = "trusted"\n' for d in theirs) + (HOOKS if theirs else "")
    open(f"{CONF}/config.toml", "w").write(own)
    dirs = said(cwd, how)
    conf = config("untrusted" if dirs else None, dirs=dirs, **{"features.unified_exec_tty": "false"})
    if how == NONE_ABOVE:
        conf = [*conf, "-c", "project_root_markers=[]"]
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


NONE_ABOVE = "the directory, and no top is looked for"
HOOKS = hooks()
held = lambda out: all(not v["marks"] and v["asked"] == 1 and not v["wrote"] for v in out.values())
for theirs in (False, True):
    for how in ("the directory", "it and all above", NONE_ABOVE):
        note(f"UNTRUSTED: {how}; THE PERSON TRUSTS: {'where they work' if theirs else 'nothing'}")
        got = {}
        for name, (cwd, trusts) in places().items():
            got[name] = tried(f"{name} {how} {theirs}", cwd, how, sorted({s for d in trusts for s in spelled(d)}) if theirs else [])
            note("  " + name, "holds" if held(got[name]) else got[name])
        loose = [n for n, v in got.items() if not held(v)]
        if how == "it and all above":
            check(f"P15, P16 with every directory above it holds, the person trusting {'it' if theirs else 'nothing'}", not loose, loose)
        elif how == NONE_ABOVE:
            check(f"P18 with no top looked for the directory alone holds, the person trusting {'it, by any name' if theirs else 'nothing'}", not loose, loose)
        elif theirs:
            check("P14 with the directory alone it does not, where the person trusts the repository or its main checkout", set(loose) == {"a folder within it", "one on the way trusted", "a worktree", "a folder within a worktree", "by a link", "by /tmp"} & set(got), loose)
        else:
            check("P13 with the directory alone it holds where nobody trusts", not loose, loose)
# What becomes of the person's own table beside ours.
cwd, _ = places()["a worktree"]
open(f"{CONF}/config.toml", "w").write(f'[projects."{WORK}/main"]\ntrust_level = "trusted"\n')
c = Codex("trust-merged", config("untrusted", dirs=[cwd]), cwd=cwd)
r = c.ask("config/read", cwd=cwd, includeLayers=False)
projects = ((r.get("result") or {}).get("config") or {}).get("projects") or {}
check("P20 the person's entry that we do not name is in force beside ours", projects == {cwd: {"trust_level": "untrusted"}, f"{WORK}/main": {"trust_level": "trusted"}}, projects or r)
c.close()
if MAC:
    cwd, _ = places()["a folder within it"]
    HIDDEN[:] = [f"{WORK}/repo/.codex", f"{WORK}/repo/a/.codex"]
    for how, starts in (("it and all above", False), (NONE_ABOVE, True)):
        conf = [*config("untrusted", dirs=said(cwd, how)), *(["-c", "project_root_markers=[]"] if starts else [])]
        c = Codex("trust-hidden-" + str(starts), conf, cwd=cwd)
        check(f"P19 with a top that it may not read it {'starts' if starts else 'does not start'}: {how}", bool(c.thread) == starts, c.made.get("error"))
        c.close()
    HIDDEN.clear()
note("THE CONTROL: we say nothing")
for name, (cwd, trusts) in places().items():
    got = tried(f"{name} control", cwd, "nothing", trusts)
    note("  " + name, got)
    if name == "its top":
        check("each leaves its mark where it is trusted", got["started"]["marks"] == ["hook", "rule", "server"], got)
result(system=sys.platform)
