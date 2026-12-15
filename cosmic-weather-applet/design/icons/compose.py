#!/usr/bin/env python3
"""Compose the weather icons from the parts drawn in VectorCraft (parts.svg).

Usage: compose.py <output directory>
"""

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

SVG = "http://www.w3.org/2000/svg"
ET.register_namespace("", SVG)

HERE = Path(__file__).parent
SHEET = ET.parse(HERE / "parts.svg").getroot()
PARTS = {e.get("id"): e for e in SHEET.iter() if e.get("id")}

# Where each part sits on the sheet: the point that a placement moves.
ANCHOR = {
    "sun": (32, 32),
    "moon": (95.5, 32.5),
    "cloud-light": (161.1, 32.65),
    "cloud-grey": (225.1, 32.65),
    "cloud-dark": (289.1, 32.65),
    "drop": (336, 23.5),
    "flake": (352, 23.5),
    "bolt": (368.75, 26),
    "fog": (417, 51),
    "cirrus": (417, 21),
}
MEMBERS = {
    "sun": ["sun-halo", *[f"sun-ray-{n}" for n in range(1, 9)], "sun-disc"],
    "sun-plain": ["sun-halo", "sun-disc"],
    "moon": ["moon-halo", "moon", "star-1", "star-2"],
    "moon-plain": ["moon"],
    "flake": ["flake-a", "flake-b", "flake-c"],
    "fog": ["fog-1", "fog-2", "fog-3"],
    "cirrus": ["cirrus-1", "cirrus-2", "cirrus-3"],
}


def number(value):
    return f"{value:.3f}".rstrip("0").rstrip(".")


def markup(element):
    text = ET.tostring(element, encoding="unicode")
    text = re.sub(r' xmlns(:\w+)?="[^"]+"', "", text)
    text = re.sub(r' (id|data-name|stroke-miterlimit)="[^"]+"', "", text)
    return re.sub(r">\s+<", "><", text).replace(" />", "/>").strip()


class Icon:
    def __init__(self, size=64):
        self.size = size
        self.body = []
        self.gradients = {}

    def place(self, part, x, y, scale=1.0, opacity=None):
        anchor = ANCHOR[part.removesuffix("-plain")]
        shift = (x - scale * anchor[0], y - scale * anchor[1])
        transform = f"translate({number(shift[0])} {number(shift[1])})"
        if scale != 1.0:
            transform += f" scale({number(scale)})"
        shapes = []
        for member in MEMBERS.get(part, [part]):
            shape = markup(PARTS[member])
            for gradient in re.findall(r"url\(#([\w-]+)\)", shape):
                self.gradients[gradient] = markup_gradient(gradient)
            shapes.append(shape)
        fade = f' opacity="{number(opacity)}"' if opacity is not None else ""
        self.body.append(f'<g transform="{transform}"{fade}>' + "".join(shapes) + "</g>")
        return self

    def raw(self, markup_text, defs=None):
        self.body.append(markup_text)
        if defs:
            self.gradients.update(defs)
        return self

    def svg(self):
        defs = "".join(self.gradients.values())
        defs = f"<defs>{defs}</defs>" if defs else ""
        size = self.size
        return (
            f'<svg xmlns="{SVG}" width="{size}" height="{size}" viewBox="0 0 {size} {size}">'
            + defs
            + "".join(self.body)
            + "</svg>\n"
        )


def markup_gradient(name):
    text = markup(PARTS[name])
    return re.sub(r"^<(\w+)", rf'<\1 id="{name}"', text, count=1)


def sky(icon, night, x, y, scale, plain=False):
    if night:
        return icon.place("moon-plain" if plain else "moon", x, y, scale * 1.18)
    return icon.place("sun-plain" if plain else "sun", x, y, scale)


def falling(icon, kinds, y, left=17, right=47, scale=1.0, lean=3.5):
    """A row of drops and flakes under a cloud, every second one a little lower."""
    step = (right - left) / max(len(kinds) - 1, 1)
    for index, kind in enumerate(kinds):
        x = left + index * step if len(kinds) > 1 else (left + right) / 2
        drop_scale = scale * (1.35 if kind == "flake" else 1.0)
        icon.place(kind, x, y + (lean if index % 2 else 0.0), drop_scale)
    return icon


def clear(night):
    icon = Icon()
    return sky(icon, night, 32, 32, 1.3 if night else 1.0)


def mostly_clear(night):
    icon = Icon()
    sky(icon, night, 27, 27, 0.84)
    return icon.place("cloud-light", 43.5, 47, 0.54)


def partly_cloudy(night):
    icon = Icon()
    sky(icon, night, 43, 22, 0.66)
    return icon.place("cloud-light", 29, 40, 0.86)


def mostly_cloudy(night):
    icon = Icon()
    sky(icon, night, 47, 17, 0.5, plain=True)
    icon.place("cloud-grey", 40, 29, 0.7)
    return icon.place("cloud-light", 28, 40, 0.86)


def overcast(_night):
    icon = Icon()
    icon.place("cloud-grey", 40, 24, 0.74)
    return icon.place("cloud-light", 28, 38, 0.92)


def high_clouds(night):
    icon = Icon()
    sky(icon, night, 32, 28, 0.92)
    return icon.place("cirrus", 32, 43, 1.08, opacity=0.94)


def fog(_night):
    icon = Icon()
    icon.place("cloud-light", 32, 24, 0.86)
    return icon.place("fog", 32, 51, 1.0)


def unknown(_night):
    return Icon().place("cloud-light", 32, 32, 0.96)


def under_cloud(tone, kinds, scale=1.0, bolt=False):
    def build(_night):
        icon = Icon()
        icon.place(tone, 32, 26, 0.96)
        if bolt:
            falling(icon, kinds, 50, left=15, right=49, scale=scale, lean=0)
            icon.place("bolt", 32.5, 48, 1.0)
        else:
            falling(icon, kinds, 50, scale=scale)
        return icon

    return build


def showers(tone, kinds, bolt=False):
    def build(night):
        icon = Icon()
        sky(icon, night, 47, 17, 0.56, plain=True)
        icon.place(tone, 30, 32, 0.9)
        if bolt:
            falling(icon, kinds, 53, left=14, right=46, lean=0)
            icon.place("bolt", 30.5, 51, 0.92)
        else:
            falling(icon, kinds, 53, left=16, right=44)
        return icon

    return build


def heavy_snow(_night):
    icon = Icon()
    icon.place("cloud-dark", 32, 23, 0.92)
    falling(icon, ["flake", "flake", "flake"], 46, left=16, right=48, lean=0)
    return falling(icon, ["flake", "flake"], 57, left=24, right=40, lean=0)


DROP, FLAKE = "drop", "flake"

# name -> (builder, has a night variant)
CONDITIONS = {
    "clear": (clear, True),
    "mostly-clear": (mostly_clear, True),
    "partly-cloudy": (partly_cloudy, True),
    "mostly-cloudy": (mostly_cloudy, True),
    "overcast": (overcast, False),
    "high-clouds": (high_clouds, True),
    "fog": (fog, False),
    "drizzle": (under_cloud("cloud-light", [DROP, DROP, DROP], scale=0.62), False),
    "light-rain": (under_cloud("cloud-light", [DROP, DROP]), False),
    "rain": (under_cloud("cloud-grey", [DROP, DROP, DROP]), False),
    "heavy-rain": (under_cloud("cloud-dark", [DROP, DROP, DROP, DROP], scale=1.2), False),
    "rain-showers": (showers("cloud-light", [DROP, DROP, DROP]), True),
    "light-sleet": (under_cloud("cloud-light", [DROP, FLAKE]), False),
    "sleet": (under_cloud("cloud-grey", [DROP, FLAKE, DROP]), False),
    "sleet-showers": (showers("cloud-light", [DROP, FLAKE, DROP]), True),
    "light-snow": (under_cloud("cloud-light", [FLAKE, FLAKE]), False),
    "snow": (under_cloud("cloud-grey", [FLAKE, FLAKE, FLAKE]), False),
    "heavy-snow": (heavy_snow, False),
    "snow-showers": (showers("cloud-light", [FLAKE, FLAKE, FLAKE]), True),
    "thunder-showers": (showers("cloud-dark", [DROP, DROP], bolt=True), True),
    "thunderstorm": (under_cloud("cloud-dark", [DROP, DROP], bolt=True), False),
    "unknown": (unknown, False),
}


def glyph(markup_text, *gradients):
    defs = {f"g{index}": gradient for index, gradient in enumerate(gradients)}
    return Icon(size=24).raw(markup_text, defs)


def vertical(name, top, bottom, y1, y2):
    return (
        f'<linearGradient id="{name}" x1="0" y1="{y1}" x2="0" y2="{y2}" gradientUnits="userSpaceOnUse">'
        f'<stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/></linearGradient>'
    )


def stroke(colour, width=1.9):
    return f'fill="none" stroke="{colour}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"'


WIND = (
    '<path d="M2.5 8.5H11.5A2.6 2.6 0 1 0 8.9 5.9M2.5 12.5H18A3 3 0 1 0 15 9.5'
    'M2.5 16.5H13A2.6 2.6 0 1 1 10.4 19.1" {paint}/>'
)
DROP_SHAPE = "M{x} {top}C{x} {top} {left} {shoulder} {left} {y}A{r} {r} 0 0 0 {right} {y}C{right} {shoulder} {x} {top} {x} {top}Z"


def teardrop(x, top, radius, height):
    y = top + height - radius
    return DROP_SHAPE.format(
        x=number(x),
        top=number(top),
        left=number(x - radius),
        right=number(x + radius),
        shoulder=number(y - radius * 0.72),
        y=number(y),
        r=number(radius),
    )


def sun_on_horizon(arrow, colour):
    return (
        f'<path d="M3 18.5H21" {stroke("#8296B5")}/>'
        '<path d="M6.3 18.5A5.7 5.7 0 0 1 17.7 18.5Z" fill="url(#g0)"/>'
        f'<path d="{arrow}" {stroke(colour)}/>'
    )


def rays(colour, inner, outer, width):
    lines = []
    for index in range(8):
        dx, dy = [(0, -1), (0.707, -0.707), (1, 0), (0.707, 0.707)][index % 4]
        sign = 1 if index < 4 else -1
        lines.append(
            f"M{number(12 + sign * dx * inner)} {number(12 + sign * dy * inner)}"
            f"L{number(12 + sign * dx * outer)} {number(12 + sign * dy * outer)}"
        )
    return f'<path d="{"".join(lines)}" {stroke(colour, width)}/>'


def warning(fill, mark):
    return glyph(
        f'<path d="M12 4 20.6 19H3.4Z" fill="{fill}" stroke="{fill}" stroke-width="2.6" stroke-linejoin="round"/>'
        f'<path d="M12 9.3V13.6" {stroke(mark, 2.1)}/><circle cx="12" cy="16.8" r="1.25" fill="{mark}"/>'
    )


def glyphs():
    return {
        "drop": glyph(
            f'<path d="{teardrop(12, 2.6, 6.6, 19)}" fill="url(#g0)"/>',
            vertical("g0", "#6FC3FF", "#1E7BDD", 3, 21.6),
        ),
        "umbrella": glyph(
            f'<path d="M12 12.4V19.2A2.3 2.3 0 0 0 16.6 19.2M12 2.4V4" {stroke("#8296B5")}/>'
            '<path d="M2.6 12.6A9.4 9.4 0 0 1 21.4 12.6Q19.8 10.9 18.27 12.6Q16.7 10.9 15.13 12.6'
            'Q13.6 10.9 12 12.6Q10.4 10.9 8.87 12.6Q7.3 10.9 5.73 12.6Q4.2 10.9 2.6 12.6Z" fill="url(#g0)"/>',
            vertical("g0", "#7FB2FF", "#3F6FE6", 3.2, 12.6),
        ),
        "wind": glyph(WIND.format(paint=stroke("#7F96B8"))),
        "gust": glyph(WIND.format(paint=stroke("#4F8FE8", 2.3))),
        "sunrise": glyph(
            sun_on_horizon("M12 9.6V3.6M9.2 6.3 12 3.5 14.8 6.3", "#FFB21E"),
            vertical("g0", "#FFE36E", "#FF9D0A", 12.8, 18.5),
        ),
        "sunset": glyph(
            sun_on_horizon("M12 3.4V9.4M9.2 6.7 12 9.5 14.8 6.7", "#FF8436"),
            vertical("g0", "#FFC24A", "#FF6B2B", 12.8, 18.5),
        ),
        "sunshine": Icon(size=24).place("sun", 12, 12, 0.42),
        "humidity": glyph(
            f'<path d="{teardrop(9.6, 3.2, 5.6, 16.4)}" fill="url(#g0)"/>'
            f'<path d="{teardrop(18, 11.6, 3.3, 9.6)}" fill="url(#g1)"/>',
            vertical("g0", "#7FE0E8", "#2495C2", 3.2, 19.6),
            vertical("g1", "#7FE0E8", "#2495C2", 11.6, 21.2),
        ),
        "uv": glyph(
            rays("#A77BF3", 8.4, 10.4, 1.9) + '<circle cx="12" cy="12" r="5.4" fill="url(#g0)"/>',
            vertical("g0", "#CDA2FF", "#7A4BE6", 6.6, 17.4),
        ),
        "thermometer": glyph(
            '<path d="M9.7 5.3A2.3 2.3 0 0 1 14.3 5.3V13.2A4.6 4.6 0 1 1 9.7 13.2Z" fill="#EEF2F8" '
            'stroke="#8FA3C2" stroke-width="1.3" stroke-linejoin="round"/>'
            '<circle cx="12" cy="17" r="2.6" fill="url(#g0)"/>'
            f'<path d="M12 8.4V16" {stroke("#F4583C", 1.9)}/>',
            vertical("g0", "#FF7A4A", "#E23A2E", 14.4, 19.6),
        ),
        **{
            f"wind-from-{name}": glyph(
                f'<path d="M12 4.5V19.5M6.5 14 12 19.5 17.5 14" transform="rotate({45 * index} 12 12)" '
                f'{stroke("#7F96B8", 2.2)}/>'
            )
            for index, name in enumerate(["n", "ne", "e", "se", "s", "sw", "w", "nw"])
        },
        "warning-2": warning("#F6D32D", "#4A3A00"),
        "warning-3": warning("#F68B1F", "#3F1D00"),
        "warning-4": warning("#E5392F", "#FFFFFF"),
        "warning-5": warning("#8E1B1B", "#FFFFFF"),
    }


def write(folder, name, icon):
    (folder / f"{name}.svg").write_text(icon.svg(), encoding="utf-8")


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    for name, (build, has_night) in CONDITIONS.items():
        if has_night:
            write(folder, f"{name}-day", build(False))
            write(folder, f"{name}-night", build(True))
        else:
            write(folder, name, build(False))
    for name, icon in glyphs().items():
        write(folder, f"glyph-{name}", icon)


if __name__ == "__main__":
    main()
