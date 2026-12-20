#!/bin/sh
# Downloads the prebuilt TDLib archive, checks its SHA-256 and unpacks it into build/tdlib.
# Bump TDLIB_VERSION, RELEASE and SHA256 together when tdlib-rs is upgraded.
set -eu

TDLIB_VERSION=1.8.61
RELEASE=v1.4.0
SHA256=997069633f54306ada33776d2c4a530017d2e7325a22e0f12701d52438c37383
ARCHIVE=tdlib-$TDLIB_VERSION-linux-x86_64.zip

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl -fsSL -o "$work/$ARCHIVE" "https://github.com/FedericoBruzzone/tdlib-rs/releases/download/$RELEASE/$ARCHIVE"
(cd "$work" && echo "$SHA256  $ARCHIVE" | sha256sum -c -)
rm -rf build/tdlib
mkdir -p build
unzip -q "$work/$ARCHIVE" -d build
