#!/bin/sh
# Builds dist/ggram-x86_64.AppImage inside the dev container (make appimage).
set -eu

APPDIR=/cargo-target/AppDir
HOOK="$APPDIR/apprun-hooks/linuxdeploy-plugin-gtk.sh"

cargo build --release
rm -rf "$APPDIR"
mkdir -p dist

# Pass 1: binary, desktop entry, icon, GTK 4 and its libraries, GStreamer (GTK's media
# backend: voice notes, videos) with the plugins installed in the container.
# Fedora keeps plugins and helpers under lib64; the plugin guesses Debian's /usr/lib.
export GSTREAMER_PLUGINS_DIR=/usr/lib64/gstreamer-1.0
export GSTREAMER_HELPERS_DIR=/usr/libexec/gstreamer-1.0
DEPLOY_GTK_VERSION=4 linuxdeploy-x86_64.AppImage \
  --appdir "$APPDIR" \
  --executable /cargo-target/release/ggram \
  --desktop-file data/dev.ggram.Ggram.desktop \
  --icon-file data/dev.ggram.Ggram.svg \
  --plugin gtk \
  --plugin gstreamer

# Catalogs for the bundled translations, found through $APPDIR/usr/share/locale at run time.
LOCALE_DIR="$APPDIR/usr/share/locale/uk/LC_MESSAGES"
mkdir -p "$LOCALE_DIR"
msgfmt --check -o "$LOCALE_DIR/ggram.mo" po/uk.po

# The GTK hook forces X11 and GTK_THEME=Adwaita: keep native Wayland and libadwaita's own styling.
sed -i '/^export GDK_BACKEND=/d; /^export GTK_THEME=/d' "$HOOK"

install -Dm644 LICENSE "$APPDIR/usr/share/licenses/ggram/LICENSE"

# Pass 2: pack the AppDir. Updaters (AppImageUpdate, Gear Lever) read the embedded update
# information and fetch the .zsync of the latest GitHub release.
NAME=ggram-x86_64.AppImage
rm -f "$NAME.zsync" "dist/$NAME.zsync"
LDAI_UPDATE_INFORMATION="gh-releases-zsync|vgovras|ggram|latest|$NAME.zsync" \
OUTPUT="dist/$NAME" linuxdeploy-x86_64.AppImage \
  --appdir "$APPDIR" \
  --output appimage

# appimagetool writes the .zsync into the working directory, not next to OUTPUT.
if [ -f "$NAME.zsync" ]; then mv "$NAME.zsync" dist/; fi
test -f "dist/$NAME.zsync"

(cd dist && sha256sum "$NAME" > "$NAME.sha256")

echo "Built dist/ggram-x86_64.AppImage"
