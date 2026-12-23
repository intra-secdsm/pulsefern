#!/usr/bin/env bash
# Packs the release build into dist/. Usage: tools/package.sh <platform name>
# Set PULSEFERN_BIN to use binaries from another folder than target/release.
set -euo pipefail
cd "$(dirname "$0")/.."
name=${1:?platform name, for example linux-x86_64}
bin=${PULSEFERN_BIN:-target/release}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
base="pulsefern-$version-$name"
stage="dist/$base"
rm -rf "$stage"
mkdir -p "$stage"
cp README.md LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt "$stage/"
case $name in
windows-*)
    cp "$bin/pulsefern.exe" "$bin/render_cli.exe" "$stage/"
    (cd dist && 7z a -tzip -bso0 "$base.zip" "$base")
    ;;
macos-*)
    app="$stage/Pulsefern.app/Contents"
    mkdir -p "$app/MacOS"
    sed "s/@VERSION@/$version/" packaging/Info.plist > "$app/Info.plist"
    cp "$bin/pulsefern" "$app/MacOS/"
    cp "$bin/render_cli" "$stage/"
    # Ad-hoc signature: required on Apple Silicon, but not a developer identity.
    codesign --force --sign - "$stage/Pulsefern.app"
    (cd dist && ditto -c -k --keepParent "$base" "$base.zip")
    ;;
linux-*)
    cp "$bin/pulsefern" "$bin/render_cli" packaging/pulsefern.desktop "$stage/"
    tar -C dist -czf "dist/$base.tar.gz" "$base"
    ;;
*)
    echo "unknown platform $name" >&2
    exit 1
    ;;
esac
rm -rf "$stage"
ls -l dist
