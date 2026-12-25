"""Colour arithmetic: OKLCH, contrast as WCAG counts it, and the colour of a hue at a wanted contrast."""

import math


def _to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def _from_linear(c):
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


def channels(hex_):
    return [int(hex_[i : i + 2], 16) / 255 for i in (1, 3, 5)]


def oklch(lightness, chroma, hue):
    """The hex of an OKLCH colour, cut to what sRGB has."""
    a, b = chroma * math.cos(math.radians(hue)), chroma * math.sin(math.radians(hue))
    l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (lightness - 0.0894841775 * a - 1.2914855480 * b) ** 3
    rgb = (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )
    return "#" + "".join("%02x" % round(255 * _from_linear(min(1, max(0, v)))) for v in rgb)


def luminance(hex_):
    r, g, b = (_to_linear(c) for c in channels(hex_))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def at_contrast(ground, ratio, chroma, hue, lighter=True):
    """The colour of this hue whose contrast with `ground` is `ratio`, on its lighter or its darker side."""
    low, high = 0.0, 1.0
    for _ in range(30):
        mid = (low + high) / 2
        rel = (luminance(oklch(mid, chroma, hue)) + 0.05) / (luminance(ground) + 0.05)
        too_dark = rel < ratio if lighter else 1 / rel > ratio
        low, high = (mid, high) if too_dark else (low, mid)
    return oklch((low + high) / 2, chroma, hue)
