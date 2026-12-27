#!/usr/bin/env python3
"""remote.py [folder]: which remote a directory is a checkout of and where its top is, read from git's files as the node would,
beside what git says (EXP-20261227-nxk3yk). With a folder: counts what kinds of checkouts are under it, and prints no address."""
import collections, os, re, subprocess, sys, tempfile


def config(path):
    """`{section: {key: value}}` of a file of git's, a section's name after its head's words."""
    out, section = collections.defaultdict(dict), None
    try:
        text = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return out
    for line in text.splitlines():
        line = line.strip()
        if m := re.match(r'\[\s*([\w.-]+)(?:\s+"((?:[^"\\]|\\.)*)")?\s*\]', line):
            section = (m[1].lower(), re.sub(r"\\(.)", r"\1", m[2] or ""))
        elif section and "=" in line and line[0] not in "#;":
            k, v = line.split("=", 1)
            v = v.strip()
            m = re.match(r'"((?:[^"\\]|\\.)*)"', v)
            out[section][k.strip().lower()] = m[1] if m else re.split(r"\s[#;]", v)[0]
    return out


def top(d):
    while not os.path.exists(f"{d}/.git"):
        if d == "/":
            return None
        d = os.path.dirname(d)
    return d


def common(at):
    git = f"{at}/.git"
    if os.path.isfile(git):
        git = os.path.join(at, open(git).read().split("gitdir:", 1)[1].strip())
        if os.path.exists(f"{git}/commondir"):
            git = os.path.join(git, open(f"{git}/commondir").read().strip())
    return git


def remote(d):
    at = top(os.path.realpath(d))
    if not at:
        return None, None
    all_ = {name: v["url"] for (kind, name), v in config(f"{common(at)}/config").items() if kind == "remote" and v.get("url")}
    return at, all_.get("origin") or (next(iter(all_.values())) if len(all_) == 1 else None)


def name(url):
    """Host and path; none for a path of this machine's."""
    if m := re.match(r"[a-z+]+://(?:[^/@]*@)?([^/:]+)(?::\d+)?/(.+)", url, re.I):
        host, path = m[1], m[2]
    elif m := re.match(r"(?:[^/@:]+@)?([^/:]+):(?!/?/)(.+)", url):
        host, path = m[1], m[2]
    else:
        return None
    if url.lower().startswith("file:"):
        return None
    path = re.sub(r"\.git$", "", path.strip("/"))
    return f"{host.lower()}/{path}"


def git(d, *args, home=None):
    env = {**os.environ, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": f"{home}/gitconfig" if home else os.devnull}
    r = subprocess.run(["git", "-C", d, *args], capture_output=True, text=True, env=env)
    return r.stdout.strip() if r.returncode == 0 else None


def kinds(root):
    seen = collections.Counter()
    for d, dirs, files in os.walk(root):
        if ".git" in dirs + files:
            at, url = remote(d)
            c = config(f"{common(d)}/config")
            names = [n for (k, n) in c if k == "remote"]
            seen["checkouts"] += 1
            seen["none" if not names else "origin" if "origin" in names else "another alone" if len(names) == 1 else "several, no origin"] += 1
            seen["with a credential"] += bool(url and re.match(r"https?://[^/@]+@", url))
            seen["no name of a host's"] += bool(url and not name(url))
            seen["as git says"] += url == git(d, "remote", "get-url", "origin") or "origin" not in names
            if d.count("/") - root.count("/") > 6:
                dirs[:] = []
        dirs[:] = [x for x in dirs if x not in (".git", "node_modules", "target", ".direnv", "result")]
    print(dict(seen))


if sys.argv[1:]:
    kinds(os.path.expanduser(sys.argv[1])); sys.exit()

D = os.path.realpath(tempfile.mkdtemp())
bad = 0


def case(what, d, home=None, differs=False):
    global bad
    at, url = remote(d)
    says = (git(d, "rev-parse", "--show-toplevel", home=home), git(d, "remote", "get-url", "origin", home=home))
    same = (at, url) == says
    bad += same == differs
    print(f"{'same  ' if same else 'OTHER '} {what}: {url!r}" + ("" if same else f", and git: {says[1]!r}, top {at == says[0]}"))


def made(name_, url):
    d = f"{D}/{name_}"
    subprocess.run(["git", "init", "-q", d], check=True)
    git(d, "-c", "user.name=x", "-c", "user.email=x", "commit", "-q", "--allow-empty", "-m", "x")
    if url:
        git(d, "remote", "add", "origin", url)
    os.makedirs(f"{d}/deep/er", exist_ok=True)
    return d


urls = ["git@github.com:some/thing.git", "ssh://git@github.com:22/some/thing", "https://me:secret@GitHub.com/some/thing.git", "https://github.com/some/thing/", "git://github.com/some/thing.git", "github.com:some/thing"]
for i, u in enumerate(urls):
    case(f"a clone by {u.split('@')[-1]}", made(f"c{i}", u) + "/deep/er")
a = made("a", urls[0])
git(a, "worktree", "add", "-q", f"{D}/a-tree"); case("a linked worktree", f"{D}/a-tree")
subprocess.run(["git", "clone", "-q", "--bare", a, f"{D}/b/.bare"], check=True)
git(f"{D}/b/.bare", "remote", "set-url", "origin", urls[0]); git(f"{D}/b/.bare", "worktree", "add", "-q", f"{D}/b/main", "HEAD")
case("a worktree of a bare repository", f"{D}/b/main")
sup = made("super", urls[3])
git(sup, "-c", "protocol.file.allow=always", "submodule", "add", "-q", a, "mod"); git(f"{sup}/mod", "remote", "set-url", "origin", "git@github.com:some/module.git")
case("a submodule", f"{sup}/mod"); case("beside it", f"{sup}/deep")
s = f"{D}/sep"; subprocess.run(["git", "init", "-q", "--separate-git-dir", f"{D}/sep.git", s], check=True); git(s, "remote", "add", "origin", urls[1]); case("a git directory elsewhere", s)
q = made("quoted", None); open(f"{q}/.git/config", "a").write('[remote "origin"]\n\turl = "https://github.com/some/thing.git" ; ours\n'); case("written by hand, quoted, with a comment", q)
n = made("none", None); case("no remote", n)
w = made("worktree-config", urls[0]); git(w, "config", "extensions.worktreeConfig", "true"); git(w, "config", "--worktree", "remote.origin.url", "https://github.com/other/one"); case("a worktree's own config", w, differs=True)
io = made("instead", "gh:some/thing"); open(f"{D}/gitconfig", "w").write('[url "git@github.com:"]\n\tinsteadOf = gh:\n'); case("insteadOf in the user's config", io, home=D, differs=True)
inc = made("include", None); open(f"{D}/inc", "w").write('[remote "origin"]\n\turl = git@github.com:some/thing\n'); git(inc, "config", "include.path", f"{D}/inc"); case("a remote by an include", inc, differs=True)
two = made("two", None); git(two, "remote", "add", "upstream", urls[0]); print("another name alone:", remote(two)[1] == urls[0]); git(two, "remote", "add", "fork", urls[3]); print("two and no origin: none", remote(two)[1] is None)
print("names:", {name(u) for u in urls}, name("gh:some/thing"), [name(u) for u in ("/srv/git/thing.git", "file:///srv/thing", "../thing", "https://gitlab.com/a/b/c.git", "git@github.com:Some/Thing")])
print("as predicted" if not bad else f"{bad} not as predicted")
sys.exit(bool(bad))
