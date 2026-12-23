# Theming roadmap

Settings that `theme.toml` does not have yet. They would let a theme such as `retro.toml` change how the desktop feels, not only its colours.

Today a theme can set: colours (all 13), glass (opacity, blur, window opacity), shape (gaps, screen edge, border width, a corner radius per element, the gap under the bar), font (family or file, size), bar style (island or attached), control depth (layered or flat), and asset packs (icons, app icons, wallpaper). The full list is in **Keys you can set today** below.

## Keys you can set today

A theme is a TOML file in `~/.config/olaf/themes/`. Its file name is the name you see on its card in Settings › Appearance and in the bar's theme strip (Super+Shift+T). To change a look, edit its file, then pick it again or press **Apply again** in Settings. A key you leave out keeps its default, and the defaults are the Dark look.

| Section | Key | Values | What it changes |
|---|---|---|---|
| `[colors]` | `mode` | `"dark"` \| `"light"` | The base palette that any colour you leave out comes from. |
| | `accent` | `"#RRGGBB"` | Selection, focus border, sliders, toggles. |
| | `background` `surface` `raised` `control` `line` | `"#RRGGBB"` | Backdrop, panels, cards, control fills, hairlines. |
| | `text` `text_secondary` `text_tertiary` `on_accent` | `"#RRGGBB"` | Text colours; `on_accent` is text on accent fills. |
| | `success` `warning` `danger` | `"#RRGGBB"` | Status colours. |
| `[glass]` | `opacity` | 0.3 to 1 | How solid the bar and popups are. |
| | `blur` `blur_passes` `saturation` | px, 1 to 4, ~1.4 | Frost behind glass (SwayFX only). |
| | `border` | 0 to 0.5 | Strength of the hairlines inside panels. |
| | `windows` | 0.5 to 1 | Opacity of Terminal and Settings (other apps stay solid). |
| | `windows_blur` | `true` \| `false` | Frost behind Terminal and Settings. |
| `[shape]` | `radius` | px | Window corners; the other radii follow it unless set. |
| | `bar` `popups` `buttons` `sliders` `icons` `cards` | px | Corner radius of each element on its own. |
| | `gap` | px | Space between tiled windows. |
| | `edge` | px | Space between the screen edge and the windows, bar and popups. |
| | `bar_gap` | px | Space between the bar and the windows (default: `edge`). |
| | `border_width` | px | Window borders, and the rim of the bar and popups. |
| `[glass]` | `clear` | `0` to `1` | Clear glass: on a wallpaper the text reads on (dark for Dark, light for Light, measured at the top where the bar sits) the bar and drop-downs use this opacity and no outline, just the frost. Left out: always `opacity`. Dark ships 0.10. |
| `[edges]` | `windows` `focused` `bar` `popups` | `{ color = "#RRGGBB" \| "accent", opacity = 0 to 1 }` | The outline around unfocused windows, the focused window, the bar island and popups. Left out: a see-through hairline (accent when focused). |
| `[pixels]` | `hairline` `blur_clip` `solid_window_edges` | `true`/`false`, `"shape"`/`"none"`, `true`/`false` | How edges land on the screen at any display scale: outlines of the bar, drop-downs and cards exactly 1 screen pixel; the frost behind the bar and drop-downs cut to their rounded corners (smooth) or off; unfocused window outlines one solid colour. Defaults: `true`, `"shape"`, `true`. |
| `[bar]` | `style` | `"island"` \| `"attached"` | A floating rounded bar, or one flush with the top edge. |
| `[font]` | `ui` `mono` | a family name or a font file path | The interface font and the terminal font. |
| | `size` | 9 to 20 | Base text size. Small labels never go below 13 px, captions below 12 px. |
| `[controls]` | `depth` | `"layered"` \| `"flat"` | See below. |
| | `groove` | 0 to 1.5 | How deep the grooves look (1 = default). |
| `[assets]` | `icons` `app_icons` | a folder, or `pack/icons` inside an asset pack | Icon packs (`<name>.svg` files). |
| | `wallpaper` | an image path, or `pack/wallpapers/x.png` | The wallpaper. |

### Control depth (`[controls]`)

`depth = "layered"` (the default) is the macOS-style layering:
- The Control Center card is lifted off the desktop. Its tile group sits in a deep groove and the tiles stand up out of it. Sound, Display and Power mode sit in lighter wells.
- **Sliders** (volume, brightness, in the bar's popups and in Settings): the track is a groove and the fill stands up out of it, lit from above.
- **Segmented controls** (Power mode, display scale): the track is a groove and the chosen option stands up.
- **Text fields** (launcher search, Wi-Fi password, the shortcut filter): pressed in, so they read as "type here".

`depth = "flat"` puts everything back on one plane, exactly as it was before the layering. To go back for one theme, set it in that file:

```toml
[controls]
depth = "flat"
```

`groove` only changes how dark the grooves and wells are. Try `0.6` for a subtle look or `1.4` for a deep one. The bar itself always stays flat.

**Do first:** corner style (1), uppercase and letter spacing (2), UI text renaming (3), the CRT overlay (4), and swaylock and mako following the theme (7).

## 1. Shape and lines
- **Corner style:** `round | chamfer | bracket`. Cut 45° corners, or HUD corner brackets on popups and cards. A radius alone can't do this.
- **Line width per element:** separate border widths for the bar, popups, cards and buttons. Optionally a double-line style.
- **Glow:** a soft bloom on accent lines and text, like lit panel edges or CRT text.
- **Focused and inactive border colours** as theme colours of their own. Today they are the accent and a fixed see-through hairline.

## 2. Typography
- **Uppercase** for labels and headers.
- **Letter spacing,** for wide, engraved-looking labels.
- **A separate header/label font** from the body font, plus font weight.
- **Pixel-font mode:** no anti-aliasing, for bitmap fonts.

## 3. Words
- **UI text renaming,** e.g. Workspace → Deck, Settings → Systems, Layout → Formation.
- **Workspace label format:** `1`, `01`, `DECK 01`, hex, or glyphs from a font.
- **Clock format string:** 24-hour time, or a custom "stardate".

## 4. Screen effects
- **CRT overlay:** scanlines, flicker, grain and vignette, each with on/off and strength. SwayFX has no custom shaders, so this would be a click-through layer-shell surface. It costs some GPU.
- **Dim inactive windows** (SwayFX `default_dim_inactive`, plus a dim colour). SwayFX supports this, but it isn't exposed as a setting.

## 5. Motion and sound
- **How panels appear:** fade, slide, scanline wipe, or text typed on.
- **Sound pack** in `assets/<pack>/sounds/`: panel open and close, click, alert, low battery.

## 6. Bar
- **Position:** top or bottom.
- **Height.**
- **Which items it shows, and in what order.**
- **Separator style:** `│`, `//`, `▌`.

## 6b. Popup placement
- **Where each popup opens,** set per popup: launcher, layout, workspaces, Control Center, Wi-Fi, Bluetooth, sound, battery, keyboard guide, and the OSD.
- **Anchor:** under its bar button (today), or a fixed spot: `top-left | top | top-right | left | center | right | bottom-left | bottom | bottom-right`.
- **Offset** from the anchor, in px, on top of the screen edge gap.
- **Size,** for popups where it makes sense (launcher width, workspace preview size).
- **Follow the bar,** so a bottom bar opens its popups upward.
- Example:
  ```toml
  [popups.launcher]
  anchor = "center"
  [popups.osd]
  anchor = "bottom"
  offset = [0, 40]
  ```

## 7. Outside our widgets
- **Terminal (foot):** the full 16-colour ANSI palette and the cursor style.
- **Third-party apps:** GTK theme, icon theme and cursor theme, so Firefox and Files aren't stock Adwaita.
- **swaylock and mako** following the theme. Their colours are hardcoded today.
- **Window title bars:** on or off, mono uppercase titles, alignment.

## 8. Textures and live wallpaper
- **Surface textures:** an image from the asset pack behind popups and the bar, such as brushed metal or panel plating.
- **Animated wallpaper,** such as a slow starfield. It is the one item here that costs real CPU and battery.
