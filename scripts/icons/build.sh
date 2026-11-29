#!/bin/sh
# make icons: the design's icons (stroke paths from the mockups) as filled symbolic SVGs.
# GTK's symbolic renderer fills every path, so strokes are converted to filled outlines.
set -eu
raw="$(mktemp -d)"
sh scripts/icons/design-icons.sh "$raw"
for icon in "$raw"/*.svg; do
  name="$(basename "$icon")"
  case "$name" in
    # Drawn by hand as filled rings: the converter's polygons look rough at these sizes.
    ggram-search-symbolic.svg | ggram-emoji-symbolic.svg) continue ;;
  esac
  python3 scripts/icons/stroke2fill.py "$icon" "data/icons/$name"
done
rm -r "$raw"
