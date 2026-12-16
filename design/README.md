# Design

The source files for Tessera's artwork.

- `tessera-icon.svg` is the app icon, an Inkscape SVG with three layers: Background, Mosaic (the empty tiles) and Note (the lit tiles). Edit this one.
- `tessera-icon-fullbleed.svg` is the same icon with square corners, for places that round it themselves (Apple touch icon, Android).
- `tools/make.py` draws both SVGs from a tile map. `tools/assets.py` exports everything from them: the PNGs in `web/icons/`, the Android icon in `android/res/`, and the Home Assistant add-on icon.

After editing the SVG in Inkscape, copy `tessera-icon.svg` to `web/icons/icon.svg`, re-export the PNGs, and rebuild (`deno task build` in `frontend/`, then `cargo build --release`).
