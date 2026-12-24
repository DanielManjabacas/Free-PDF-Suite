"""Makes lucide-subset.ttf, with only the icons that the apps use.

Usage: pip install fonttools, npm install lucide-static, and then
    python icons.py node_modules/lucide-static

To add an icon, add its name here and its letter to `Icon` in ../src/icons.rs.
"""

import json
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ICONS = """
arrow-left arrow-right check chevron-down chevron-left chevron-right chevron-up chevrons-left
chevrons-right download file file-plus-corner file-text folder-open highlighter image-plus layout-grid list-checks
list-plus list-tree move-horizontal pencil plus printer redo-2 rotate-cw save scissors search shrink signature stamp
sticky-note text-cursor-input trash-2 type undo-2 x zoom-in zoom-out
""".split()

source = Path(sys.argv[1])
folder = Path(__file__).parent
letters = json.loads((source / "font/codepoints.json").read_text())
font = TTFont(source / "font/lucide.ttf")
del font["GSUB"]  # The names of the icons as ligatures.

options = subset.Options()
options.name_IDs = ["*"]
subsetter = subset.Subsetter(options)
subsetter.populate(unicodes=[letters[name] for name in ICONS])
subsetter.subset(font)

# The license asks for its text in every copy, and the apps are single files.
font["name"].setName((source / "LICENSE").read_text(), 13, 3, 1, 0x409)
font.save(folder / "lucide-subset.ttf")
for name in ICONS:
    print(f"{letters[name]:x} {name}")
