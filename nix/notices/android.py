#!/usr/bin/env python3
"""What the Android app's release has in it by Gradle's word, with the licence each one's POM names, into android.json beside
this. It needs the network and the android shell, so it is run by hand after a change of the app's dependencies, and the flake's
check says when: nix develop .#android -c python3 nix/notices/android.py"""
import hashlib, json, os, re, subprocess, sys, tempfile, xml.etree.ElementTree as ET
from pathlib import Path

root = Path(__file__).resolve().parents[2]
SPDX = {"apache": "Apache-2.0", "mit license": "MIT", "lgpl": "LGPL-2.1-or-later", "bsd": "BSD-3-Clause"}


def build_files(root=root):
    """The files that say what the app depends on, as one hash; the check compares it. The number of a test build is none
    of it."""
    files = sorted((root / "android").glob("*.gradle.kts")) + sorted((root / "android").glob("*/build.gradle.kts"))
    return hashlib.sha256(b"".join(re.sub(rb"(?m)^(\s*//|val DUSK = ).*\n", b"", f.read_bytes()) for f in files)).hexdigest()


def licences(cache, group, name, version, seen=()):
    """What a POM names, or its parent's."""
    pom = next(cache.glob(f"{group}/{name}/{version}/*/*.pom"), None)
    if pom is None:
        sys.exit(f"no POM for {group}:{name}:{version}")
    x = ET.fromstring(re.sub(r'\sxmlns="[^"]+"', "", pom.read_text(), count=1))
    if found := [n.text.strip() for n in x.findall("licenses/license/name")]:
        return found
    p = x.find("parent")
    return licences(cache, *(p.find(k).text for k in ("groupId", "artifactId", "version"))) if p is not None else []


if __name__ == "__main__":
    home = Path(os.environ["GRADLE_USER_HOME"])
    with tempfile.TemporaryDirectory() as t:
        tree = subprocess.run(["gradle", "--no-daemon", "--project-cache-dir", t, "-q", ":app:dependencies", "--configuration", "releaseRuntimeClasspath"],
                              cwd=root / "android", check=True, stdout=subprocess.PIPE, text=True).stdout
    found = {}
    for line in tree.splitlines():
        if m := re.search(r"--- ([\w.\-]+):([\w.\-]+)(?::([\w.\-]+))?(?: -> ([\w.\-]+))?(?: \([*c]\))*$", line):
            group, name, asked, got = m.groups()
            found[f"{group}:{name}"] = (group, name, got or asked)
    out = {}
    for key, (group, name, version) in sorted(found.items()):
        if name.endswith("-bom"):  # a list of versions, with no code
            continue
        named = licences(home / "caches/modules-2/files-2.1", group, name, version)
        spdx = sorted({next((v for k, v in SPDX.items() if k in n.lower()), f"unknown: {n}") for n in named}) or ["unknown: none named"]
        out[key] = {"version": version, "licence": " OR ".join(spdx)}
    (root / "nix/notices/android.json").write_text(json.dumps({"build_files": build_files(), "modules": out}, indent=1) + "\n")
