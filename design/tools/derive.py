"""How the four themes in design/tokens.json were found: a ground, then every other colour from a hue, a chroma and
a contrast ratio against that ground. So ornament is quiet by number and the three texts are three clear steps.

    nix run .#design -- derive            # what this recipe gives, and where the tokens differ from it
    nix run .#design -- derive --write    # put it into design/tokens.json; then `cargo xtask tokens`

A new theme is a new call of `night` with its ground, its shade and its seven leaves."""

import json

from colour import at_contrast, channels, oklch
from theme import SEAL_PARTS, THEMES, TOKENS, value

# The hues of the eight seals, by the stone's name; ash has a quarter of the others' chroma.
STONES = {"clay": 42, "moss": 135, "slate": 245, "lilac": 300, "sand": 88, "sea": 190, "plum": 345, "ash": 200}


def seals(light=False, chroma=1.0):
    """The seals' stones, all of one lightness, so that none calls louder than another."""
    steps = (
        ((0.925, 0.018), (0.66, 0.055), (0.76, 0.055), (0.40, 0.050))
        if light
        else ((0.225, 0.012), (0.37, 0.032), (0.56, 0.050), (0.79, 0.040))
    )
    return {
        name: {part: oklch(l, c * chroma * (0.25 if name == "ash" else 1), hue) for part, (l, c) in zip(SEAL_PARTS, steps)}
        for name, hue in STONES.items()
    }


# The parts of code: three hues that mean nothing else, (hue, chroma), quiet and of one weight. What needs you and what failed are not
# among them. Their contrast is against the lightest ground that code has at night, a fence's.
CODE = {"code-word": (292, 0.062), "code-text": (238, 0.055), "code-value": (112, 0.058)}


def night(ground, shade, leaves, text=(84, 0.022), dim=(120, 0.010), rule=(75, 0.006), corner=None):
    """`shade`: (hue, chroma) of the strip at head and foot. `leaves`: seven of (ratio, hue, chroma)."""

    def up(ratio, hue, chroma):
        return at_contrast(ground, ratio, chroma, hue)

    roles = {
        "ground": ground,
        "shade": up(1.10, *shade),
        "surface": up(1.10, *rule),
        "rule": up(1.5, *rule),
        "rule-strong": up(2.5, *rule),
        "text": up(14.6, *text),
        "text-soft": up(8.6, text[0], text[1] * 0.75),
        "text-dim": up(5.3, *dim),
        "corner": up(2.3, 14, 0.06) if corner else up(2.5, *rule),
        "plan": up(1.26, *shade),
        "plan-dot": up(1.8, shade[0], shade[1] * 1.1),
        "attention": up(9.8, 76, 0.074),
        "attention-edge": up(13.2, 84, 0.045),
        "attention-rule": up(4.4, 66, 0.062),
        "attention-vein": up(2.4, 62, 0.045),
        "attention-wash": up(1.26, 66, 0.022),
        "place": oklch(0.555, 0.150, 21),
        "place-edge": oklch(0.70, 0.085, 26),
        "place-vein": up(1.3, 18, 0.05),
        "run": oklch(0.68, 0.062, 178),
        "run-bright": oklch(0.76, 0.058, 174),
        "run-mid": up(2.6, 188, 0.038),
        "run-dot": up(1.6, 190, 0.026),
        "run-wash": up(1.20, 188, 0.018),
        "bad": oklch(0.735, 0.088, 352),
        "bad-dot": up(2.2, 354, 0.07),
        "bad-wash": up(1.20, 352, 0.026),
    }
    roles.update({f"leaf-{i + 1}": up(ratio, hue, chroma) for i, (ratio, hue, chroma) in enumerate(leaves)})
    roles.update({name: at_contrast(roles["surface"], 8.4, chroma, hue) for name, (hue, chroma) in CODE.items()})
    return roles


def day():
    """The light theme. Lamp yellow stands only behind what needs the person."""
    ground = "#f1e9db"

    def down(ratio, chroma, hue):
        return at_contrast(ground, ratio, chroma, hue, lighter=False)

    teal, blue, green = down(1.17, 0.026, 160), down(1.19, 0.026, 225), down(1.22, 0.030, 140)
    roles = {
        "ground": ground,
        "shade": down(1.08, 0.018, 125),
        "surface": "#f8f2e7",
        "rule": down(1.42, 0.022, 165),
        "rule-strong": down(2.5, 0.035, 178),
        "text": down(14.2, 0.026, 205),
        "text-soft": down(8.6, 0.024, 205),
        "text-dim": down(5.4, 0.020, 195),
        "corner": down(2.5, 0.035, 178),
        "plan": down(1.24, 0.035, 170),
        "plan-dot": down(1.6, 0.04, 170),
        "attention": down(5.7, 0.115, 48),
        "attention-edge": down(8.0, 0.09, 44),
        "attention-rule": down(2.7, 0.115, 58),
        "attention-vein": down(1.7, 0.11, 66),
        "attention-wash": down(1.30, 0.125, 76),
        "place": oklch(0.54, 0.19, 30),
        "place-edge": oklch(0.40, 0.14, 28),
        "place-vein": down(1.2, 0.05, 20),
        "run": oklch(0.49, 0.078, 184),
        "run-bright": oklch(0.45, 0.075, 184),
        "run-mid": down(2.6, 0.07, 180),
        "run-dot": down(1.45, 0.045, 178),
        "run-wash": down(1.12, 0.024, 175),
        "bad": oklch(0.46, 0.155, 345),
        "bad-dot": down(2.4, 0.11, 355),
        "bad-wash": down(1.13, 0.030, 355),
    }
    roles.update({f"leaf-{i + 1}": c for i, c in enumerate((teal, blue, teal, green, teal, green, blue))})
    # By day an added line's ground is the darkest that code has, and a hue is seen only with more of it.
    roles.update({name: at_contrast(roles["run-wash"], 6.4, 1.35 * chroma, hue, lighter=False) for name, (hue, chroma) in CODE.items()})
    return roles


TEAL, BLUE, GREEN = (1.27, 190, 0.013), (1.25, 236, 0.020), (1.33, 152, 0.016)
RED, WINE = (1.27, 14, 0.018), (1.24, 350, 0.016)


def themes():
    calm_blue, calm_green = (1.25, 236, 0.018), (1.32, 152, 0.015)
    return {
        # Teal in the shade and in six leaves, lac in the seventh and in the corners.
        "dusk": night(
            "#121010",
            (196, 0.018),
            (TEAL, (1.42, 14, 0.045), TEAL, calm_blue, TEAL, calm_green, calm_blue),
            dim=(170, 0.012),
            rule=(35, 0.006),
            corner=True,
        ),
        # A warm black, and teal in the shade.
        "soot": night("#11100e", (192, 0.018), (TEAL, BLUE, TEAL, GREEN, TEAL, GREEN, BLUE), dim=(170, 0.014)),
        # The red is only in the strips and in the leaves.
        "lac": night("#131010", (8, 0.020), (RED, WINE, RED, (1.30, 190, 0.012), RED, WINE, RED), dim=(40, 0.010), rule=(20, 0.006)),
        "day": day(),
    }


def run(write=False):
    made = {**{("theme", n, r): h for n, t in themes().items() for r, h in t.items()}}
    for time, light, chroma in (("night", False, 0.82), ("day", True, 1.0)):
        made.update({("seal", time, f"{stone}-{part}"): h for stone, parts in seals(light, chroma).items() for part, h in parts.items()})
    tokens = json.loads(TOKENS.read_text())
    off = [(at, value(tokens, *at), h) for at, h in made.items() if value(tokens, *at) != h]
    for at, there, h in off:
        print(f"{'.'.join(at)}: the tokens say {there}, the recipe {h}")
    print(f"{len(made)} colours of {len(THEMES)} themes and the seals, {len(off)} differ")
    if write and off:
        for (group, name, role), _, h in off:
            node = tokens[group].setdefault(name, {}).setdefault(role, {})
            node["$value"] = {"colorSpace": "srgb", "components": [round(c, 4) for c in channels(h)], "hex": h}
        TOKENS.write_text(dump(tokens))
        print(f"written to {TOKENS}; now `cargo xtask tokens`")
    return 0 if write or not off else 1


def dump(node, indent=0, width=124):
    """JSON with whatever fits on a line on one, as the file has it."""
    line = json.dumps(node, ensure_ascii=False)
    pad = "  " * indent
    if not isinstance(node, dict) or (indent > 1 and len(line) + len(pad) <= width):
        return line
    body = ",\n".join(f"{pad}  {json.dumps(k, ensure_ascii=False)}: {dump(v, indent + 1, width)}" for k, v in node.items())
    return f"{{\n{body}\n{pad}}}" + ("" if indent else "\n")
