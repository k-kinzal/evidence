#!/bin/sh
set -eu

if [ "$(uname -s)" != Darwin ]; then
    echo "The app bundle must be built on macOS." >&2
    exit 1
fi

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo=$(CDPATH= cd -- "$script_dir/../../.." && pwd)
target_dir=${1:-"$repo/target/evidence-desktop"}

cargo build --locked --manifest-path "$script_dir/../Cargo.toml" --target-dir "$target_dir"
app="$target_dir/Evidence Workbench.app"
mkdir -p "$app/Contents/MacOS"
install -m 755 "$target_dir/debug/evidence-gui" "$app/Contents/MacOS/evidence-gui"
install -m 644 "$script_dir/Info.plist" "$app/Contents/Info.plist"
codesign --force --sign - "$app"
printf '%s\n' "$app"
