"""Turn the bundled variable DM Sans into a TTF for the phone widgets klue-report draws.

Widgets use weights and optical sizes between the static ones the app has. usvg can set a
variable font's axes, so one file does for all of them. It gets a family name of its own, so
it's never picked for the app's text. Run from the repo root:

    python tools/fonts/variable_for_widgets.py crates/klue-app/assets/fonts crates/klue-report/assets/fonts
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont

FAMILY = "DM Sans Variable"


def main(source: str, dest: str) -> None:
    font = TTFont(Path(source) / "dm-sans-latin.woff2")
    font.flavor = None
    for rec in list(font["name"].names):
        if rec.nameID in (1, 4, 6, 16):
            text = FAMILY.replace(" ", "") if rec.nameID == 6 else FAMILY
            font["name"].setName(text, rec.nameID, rec.platformID, rec.platEncID, rec.langID)
    path = Path(dest) / "dm-sans-variable.ttf"
    font.save(path)
    print(f"{path.name}: {path.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
