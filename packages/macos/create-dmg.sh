#!/bin/bash
# Creates a styled drag-and-drop macOS .dmg installer with Retina background, custom volume icon,
# and positioned Rustmius.app -> Applications layout.
# Usage: packages/macos/create-dmg.sh <path/to/Rustmius.app> <output.dmg>
set -euo pipefail

script_dir="$(cd "$(dirname "$0")" && pwd)"
app_path="${1:?Usage: create-dmg.sh <Rustmius.app> <output.dmg>}"
out_dmg="${2:?Usage: create-dmg.sh <Rustmius.app> <output.dmg>}"

if [ ! -d "$app_path" ]; then
    echo "App bundle not found: $app_path" >&2
    exit 1
fi

app_abs="$(cd "$(dirname "$app_path")" && pwd)/$(basename "$app_path")"
mkdir -p "$(dirname "$out_dmg")"
out_abs="$(cd "$(dirname "$out_dmg")" && pwd)/$(basename "$out_dmg")"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

bg_1x="$script_dir/dmg-background.png"
bg_2x="$script_dir/dmg-background@2x.png"
bg_file="$bg_1x"
if command -v tiffutil >/dev/null 2>&1 && [ -f "$bg_1x" ] && [ -f "$bg_2x" ]; then
    tiffutil -cathidpicheck "$bg_1x" "$bg_2x" -out "$work/background.tiff"
    bg_file="$work/background.tiff"
fi

vol_icon=""
if [ -f "$app_abs/Contents/Resources/rustmius.icns" ]; then
    vol_icon="$app_abs/Contents/Resources/rustmius.icns"
fi

dmgbuild_bin="${DMGBUILD:-$(command -v dmgbuild || true)}"
if [ -n "$dmgbuild_bin" ] && [ -x "$dmgbuild_bin" ]; then
    rm -f "$out_abs"
    "$dmgbuild_bin" \
        -s "$script_dir/dmg-settings.py" \
        -D "app=$app_abs" \
        -D "background=$bg_file" \
        -D "icon=$vol_icon" \
        "Rustmius" \
        "$out_abs"
    echo "Created styled DMG (dmgbuild): $out_abs"
    exit 0
fi

# Fallback when running locally on macOS without dmgbuild: build RW DMG, style with Finder, convert.
stage="$work/stage"
mkdir -p "$stage/.background"
ditto "$app_abs" "$stage/Rustmius.app"
ln -s /Applications "$stage/Applications"
cp "$bg_file" "$stage/.background/background.${bg_file##*.}"
if [ -n "$vol_icon" ]; then
    cp "$vol_icon" "$stage/.VolumeIcon.icns"
fi

rw_dmg="$work/rw.dmg"
hdiutil create -volname "Rustmius" -srcfolder "$stage" -ov -format UDRW "$rw_dmg" >/dev/null

mount_dir="$work/mnt"
mkdir -p "$mount_dir"
device=$(hdiutil attach -readwrite -noverify -noautoopen -mountpoint "$mount_dir" "$rw_dmg" \
    | awk '/^\/dev\// {print $1; exit}')

if [ -n "$vol_icon" ] && command -v SetFile >/dev/null 2>&1; then
    SetFile -a C "$mount_dir" || true
fi

bg_name="background.${bg_file##*.}"
osascript <<APPLESCRIPT || true
tell application "Finder"
    tell (POSIX file "$mount_dir" as alias)
        open
        tell container window
            set current view to icon view
            set toolbar visible to false
            set statusbar visible to false
            set the bounds to {200, 200, 860, 600}
        end tell
        set opts to the icon view options of container window
        set arrangement of opts to not arranged
        set icon size of opts to 112
        set text size of opts to 13
        set background picture of opts to file ".background:$bg_name"
        set position of item "Rustmius.app" of container window to {175, 185}
        set position of item "Applications" of container window to {485, 185}
        close
    end tell
end tell
APPLESCRIPT

sync
hdiutil detach "$device" -quiet || hdiutil detach "$device" -force -quiet || true

rm -f "$out_abs"
hdiutil convert "$rw_dmg" -format UDZO -imagekey zlib-level=9 -o "$out_abs" >/dev/null
echo "Created styled DMG (hdiutil): $out_abs"
