# dmgbuild configuration for Rustmius macOS .dmg installer.
# Invoked by packages/macos/create-dmg.sh with:
#   dmgbuild -s packages/macos/dmg-settings.py \
#     -D app=/path/to/Rustmius.app \
#     -D background=/path/to/background.tiff \
#     -D icon=/path/to/rustmius.icns \
#     "Rustmius" /path/to/output.dmg

format = "UDZO"
compression_level = 9
size = None

files = [defines["app"]]
symlinks = {"Applications": "/Applications"}

if "icon" in defines and defines["icon"]:
    icon = defines["icon"]

background = defines["background"]

window_rect = ((200, 200), (660, 400))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
sidebar_width = 0

arrange_by = None
grid_offset = (0, 0)
grid_spacing = 100
scroll_position = (0, 0)
label_pos = "bottom"
text_size = 13
icon_size = 112

icon_locations = {
    "Rustmius.app": (175, 185),
    "Applications": (485, 185),
}
