#!/usr/bin/env python3
"""Builds the SONE Symbols and SONE Emoji fonts bundled in crates/sone-gpui/assets/fonts.

Usage: gen_ui_fonts.py NotoSansSymbols2-Regular.ttf NotoColorEmoji.ttf OUT_DIR
Requires fontTools. The emoji input is the CBDT build from googlefonts/noto-emoji.

gpui drops a fallback family whose face has no glyph for 'm', so both fonts map
'm' to their space glyph. The symbols font loses every code point the emoji font
maps (the Unicode Emoji property) except the ones in TEXT_SYMBOLS, so that emoji
resolve to the emoji font and the remaining symbols stay monochrome.
"""
import sys

from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._f_v_a_r import Axis

TEXT_SYMBOLS = {0x2660, 0x2663, 0x2665, 0x2666, 0x25B6, 0x25C0}
WINDOWS_ENGLISH = (3, 1, 0x409)


def rename(font, family, postscript_name, description):
    names = font["name"]
    names.names = [n for n in names.names if n.nameID not in (16, 17, 21, 22)]
    style = "Regular"
    version = names.getDebugName(5)
    values = {
        1: family,
        2: style,
        3: f"{version};SONE;{postscript_name}",
        4: f"{family} {style}",
        5: f"{version}; modified for SONE",
        6: postscript_name,
        10: description,
    }
    for name_id, value in values.items():
        names.setName(value, name_id, *WINDOWS_ENGLISH)
    names.names = [n for n in names.names if n.platformID == 3]


def add_weight_axis(font):
    axis = Axis()
    axis.axisTag = "wght"
    axis.minValue, axis.defaultValue, axis.maxValue = 100, 400, 900
    axis.axisNameID = font["name"].addName("Weight")
    font["fvar"] = newTable("fvar")
    font["fvar"].axes = [axis]


def map_letter_m_to_space(font):
    for table in font["cmap"].tables:
        if table.isUnicode() and table.format in (4, 12):
            table.cmap[ord("m")] = "space"


def build_symbols(source, emoji_codes, out_path):
    font = TTFont(source, recalcTimestamp=False)
    removed_codes = {code for code in emoji_codes if code > 0x7F} - TEXT_SYMBOLS
    for table in font["cmap"].tables:
        if table.isUnicode():
            for code in removed_codes & set(table.cmap):
                del table.cmap[code]
    map_letter_m_to_space(font)
    add_weight_axis(font)
    rename(
        font,
        "SONE Symbols",
        "SONESymbols-Regular",
        "Modified Noto Sans Symbols 2: Unicode Emoji code points are removed from the "
        "cmap except card suits and play and reverse triangles, and U+006D maps to space.",
    )
    font.save(out_path)


def build_emoji(source, out_path):
    font = TTFont(source, recalcTimestamp=False)
    map_letter_m_to_space(font)
    add_weight_axis(font)
    rename(
        font,
        "SONE Emoji",
        "NotoColorEmoji",
        "Modified Noto Color Emoji (CBDT): family renamed and U+006D maps to space. "
        "The PostScript name stays NotoColorEmoji, which gpui matches to draw color glyphs.",
    )
    font.save(out_path)


def main():
    symbols_path, emoji_path, out_dir = sys.argv[1:4]
    emoji_codes = set(TTFont(emoji_path).getBestCmap())
    build_symbols(symbols_path, emoji_codes, f"{out_dir}/SONESymbols-Regular.ttf")
    build_emoji(emoji_path, f"{out_dir}/SONEEmoji-Regular.ttf")


main()
