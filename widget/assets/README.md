# widget/assets

Everything the desktop UI loads from disk. Installed as `/usr/share/olaf/assets/`; a user
copy in `~/.local/share/olaf/assets/` (same layout) wins over it.

```
assets/
  apps/                 built-in app tiles (also compiled into the binary)
  icons/                built-in UI icons as .svg: a template for a new icon set
                        (the compiled-in copy is crates/ui/src/icons.rs; regenerate with
                        scripts/make-assets.py)
  themes/
    ROADMAP.md          every theme key, what's planned
    <name>/             one folder per preinstalled theme
      <name>.toml       the appearance file (its name is the theme's name everywhere)
      icons/            optional: UI icons that replace the built-in ones (missing ones fall back)
      apps/             optional: app tiles that replace the built-in ones
      wallpapers/       optional: the theme's wallpaper(s)
      fonts/            optional: font files the theme names
```

Shipped today: `dark` (also the default appearance), `light`, `retro` (with its own pixel
icons and wallpaper).

## Adding a preinstalled theme

1. Make `themes/<name>/<name>.toml`: copy `dark/dark.toml` and change what you want
   (keys: `themes/ROADMAP.md`).
2. Put the theme's own files next to it. Point at them with paths relative to `assets/`:
   ```toml
   [assets]
   icons = "themes/<name>/icons"
   wallpaper = "themes/<name>/wallpapers/<file>.png"
   ```
   Absolute paths (`/usr/share/...`) and `~/...` work too.
3. Rebuild. On first start the bar and Settings copy each shipped `<name>.toml` into
   `~/.config/olaf/themes/` (once: a theme the user deletes stays deleted). The theme
   strip (Super+Shift+T) and Settings › Appearance list every file there.
