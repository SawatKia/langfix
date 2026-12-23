"""Checks the Thai table against an independent one: the Thai layout of Linux (XKB)."""

import re
from pathlib import Path

import pytest

from langfix_tools.layouts import load

XKB = Path("/usr/share/X11/xkb/symbols/th")
KEYSYMS = Path("/usr/include/X11/keysymdef.h")

ROWS = {
    "AE": "Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal",
    "AD": "Q W E R T Y U I O P LBracket RBracket",
    "AC": "A S D F G H J K L Semicolon Quote",
    "AB": "Z X C V B N M Comma Period Slash",
}


def key_names() -> dict[str, str]:
    names = {"TLDE": "Grave", "BKSL": "Backslash"}
    for row, keys in ROWS.items():
        names |= {f"{row}{i:02}": key for i, key in enumerate(keys.split(), 1)}
    return names


def keysyms() -> dict[str, str]:
    out = {}
    pattern = r"#define XK_(\w+)\s+0x([0-9a-f]+)(?:\s+/\*[ (]*U\+([0-9A-F]+))?"
    for name, code, unicode in re.findall(pattern, KEYSYMS.read_text()):
        if unicode or int(code, 16) < 256:
            out[name] = chr(int(unicode or code, 16))
    return out


def test_layouts_have_the_same_keys():
    assert load("en-us").keys() == load("th-kedmanee").keys()


@pytest.mark.skipif(not (XKB.exists() and KEYSYMS.exists()), reason="needs the X11 data files")
def test_kedmanee_matches_xkb():
    section = XKB.read_text().split('xkb_symbols "basic"')[1].split("\n};")[0]
    names, symbols, ours = key_names(), keysyms(), load("th-kedmanee")
    seen = 0
    for code, levels in re.findall(r"key\s*<(\w+)>\s*\{\s*\[([^\]]*)\]", section):
        if code in names:
            theirs = [symbols.get(s.strip(), s.strip()) for s in levels.split(",")[:2]]
            assert ours[names[code]] == theirs, names[code]
            seen += 1
    assert seen == len(names)
