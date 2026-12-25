"""The themes as the drawing takes them: read from design/tokens.json, never written here."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOKENS = ROOT / "design/tokens.json"
THEMES = ("dusk", "soot", "lac", "day")
SEAL_PARTS = ("ground", "shade", "figure", "edge")


def value(tokens, *at):
    for key in at:
        tokens = tokens.get(key, {})
    return tokens.get("$value", {}).get("hex")


def load(name, tokens=None):
    """A theme's roles by name, with the seven leaves as a list and the seals' stones as tuples."""
    tokens = tokens or json.loads(TOKENS.read_text())
    theme = {role: node["$value"]["hex"] for role, node in tokens["theme"][name].items() if not role.startswith("$")}
    theme["name"] = name
    theme["leaves"] = [theme[f"leaf-{i}"] for i in range(1, 8)]
    stones = tokens["seal"]["day" if name == "day" else "night"]
    names = sorted({k.rsplit("-", 1)[0] for k in stones if not k.startswith("$")})
    theme["seals"] = {n: tuple(stones[f"{n}-{part}"]["$value"]["hex"] for part in SEAL_PARTS) for n in names}
    return theme


def __getattr__(name):
    """`theme.DUSK` and the others, read when they are first asked for."""
    if name.lower() in THEMES:
        globals()[name] = load(name.lower())
        return globals()[name]
    raise AttributeError(name)
