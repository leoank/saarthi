"""THIRD-PARTY-NOTICES from what ../notices.nix gathered: the crates (cargo-about's JSON), libtailscale's Go modules, the
Android app's (android.json, made by android.py) and the rest, named by hand in notices.nix. Fails on a licence outside
about.toml's `accepted`, on a text it does not know and on android.json older than the app's build files.
notices.py <gathered.json> <out>"""
import collections, json, re, sys, tomllib
from pathlib import Path

from android import build_files

given = json.loads(Path(sys.argv[1]).read_text())
accepted = set(tomllib.loads(Path(given["about"]).read_text())["accepted"])
wrong = []
# What a licence's text says of itself, for the Go modules, which name none. The first that fits.
KNOWN = [
    ("MPL-2.0", "Mozilla Public License Version 2.0"), ("Apache-2.0", "Apache License Version 2.0"),
    ("ISC", "Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee"),
    ("ISC", "Permission to use, copy, modify, and distribute this software for any purpose with or without fee"),
    ("BSD-3-Clause", "Neither the name"), ("BSD-3-Clause", "may be used to endorse or promote"), ("BSD-2-Clause", "Redistributions in binary form must reproduce"),
    ("MIT", "Permission is hereby granted, free of charge"), ("Unlicense", "This is free and unencumbered software"), ("CC0-1.0", "CC0 1.0 Universal"),
]


def allowed(name, spdx):
    """One of an OR is enough; of an AND each has to be allowed."""
    if not all(any(one.strip(" ()") in accepted for one in part.split(" OR ")) for part in spdx.split(" AND ")):
        wrong.append(f"{name}: {spdx}")


def kind(name, text):
    flat = re.sub(r"\s+", " ", re.sub(r"[#*]", " ", text)).lower()
    found = next((spdx for spdx, says in KNOWN if says.lower() in flat), None)
    if found is None:
        wrong.append(f"{name}: its licence's text is not known: {flat[:80]}")
    return found or "unknown"


def plain(text):
    """Without what does not show, by which two files of one licence differ: which of them cargo-about takes is the disk's to say."""
    lines = "\n".join(l.rstrip() for l in text.replace("\r", "").split("\n"))
    return re.sub(r"\n{3,}", "\n\n", lines).strip("\n")


sections = collections.OrderedDict()  # title -> [(name, version, spdx, source)]
texts = collections.OrderedDict()  # text -> [name]


def add(section, name, version, spdx, source, text=None):
    allowed(name, spdx)
    sections.setdefault(section, []).append((name, version, spdx, source))
    if text:
        texts.setdefault(plain(text), []).append(f"{name} {version}".strip())


crates = json.loads(Path(given["crates"]).read_text())
under = collections.defaultdict(list)
for l in crates["licenses"]:
    for u in l["used_by"]:
        c = u["crate"]
        under[c["name"], c["version"]].append((l["id"], c.get("repository") or f"https://crates.io/crates/{c['name']}", l["text"]))
for (name, version), ls in sorted(under.items()):
    add("Rust crates (the programs and the app's core)", name, version, " AND ".join(sorted({i for i, _, _ in ls})), ls[0][1])
    for _, _, text in ls:
        texts.setdefault(plain(text), []).append(f"{name} {version}")

vendor = Path(given["go"]["vendor"])
for line in sorted(set(Path(given["go"]["modules"]).read_text().split("\n")) - {""}):
    module, version = line.split()
    files = [f for f in sorted((vendor / module).iterdir()) if re.match(r"(?i)(licen[cs]e|copying|notice|patents)", f.name) and f.is_file()] \
        if (vendor / module).is_dir() else []
    main = [f for f in files if re.match(r"(?i)(licen[cs]e|copying)", f.name)]
    if not main:
        wrong.append(f"{module}: no licence in its module")
        continue
    text = "\n\n".join(f.read_text() for f in files)
    add("Go modules (libtailscale)", module, version, kind(module, main[0].read_text()), f"https://pkg.go.dev/{module}@{version}", text)

for c in given["others"]:
    add(c["section"], c["name"], c["version"], c["licence"], c["source"], "\n\n".join(Path(f).read_text() for f in c["texts"]) + c.get("note", ""))

android = json.loads(Path(given["android"]).read_text())
if android["build_files"] != build_files(Path(given["root"])):
    wrong.append("nix/notices/android.json is older than the app's build files: nix develop .#android -c python3 nix/notices/android.py")
for name, m in sorted(android["modules"].items()):
    add("Android libraries (the app)", name, m["version"], m["licence"], f"https://central.sonatype.com/artifact/{name.replace(':', '/')}")

if wrong:
    sys.exit("licences that need somebody to look:\n  " + "\n  ".join(wrong))
out = ["""THIRD-PARTY NOTICES

saarthi's programs and its Android app contain the work of others, listed here with where its source is and under which
licence it is used. Of several licences one may choose from, the first allowed is taken. The licences' texts follow the lists.
Made by `nix build .#notices`; do not edit.
"""]
for title, rows in sections.items():
    out.append(f"\n== {title} ==\n")
    out += [f"{n} {v}  [{s}]  {u}" for n, v, s, u in rows]
out.append("\n\n== The licences ==")
for text, names in texts.items():
    out.append("\n" + "-" * 100 + "\n" + ", ".join(dict.fromkeys(names)) + "\n\n" + text)
Path(sys.argv[2]).write_text("\n".join(out) + "\n")
