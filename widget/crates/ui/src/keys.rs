//! The keyboard shortcuts that drive the desktop. One list, shown in the bar's
//! floating cheat sheet (Super+/) and on the Keyboard Guide page in Settings.
//! Keep in sync with overlay/de/citrissurfer/files/etc/sway/config.

pub const SUPER: &str = "❖";

pub struct Group {
    pub title: &'static str,
    pub icon: &'static str,
    pub keys: &'static [(&'static str, &'static [&'static str])],
}

pub const GROUPS: &[Group] = &[
    Group {
        title: "Apps",
        icon: "app",
        keys: &[
            ("Launcher", &[SUPER, "Space"]),
            ("Terminal", &[SUPER, "Enter"]),
            ("Files", &[SUPER, "E"]),
            ("Task manager", &["Ctrl", "⇧", "Esc"]),
            ("Browser", &[SUPER, "B"]),
            ("Settings", &[SUPER, ","]),
            ("Close window", &[SUPER, "Q"]),
        ],
    },
    Group {
        title: "Move around",
        icon: "grid",
        keys: &[
            ("Focus window", &[SUPER, "←↓↑→"]),
            ("Move window (keeps the layout)", &[SUPER, "⇧", "←↓↑→"]),
            ("Swap with master", &[SUPER, "⇧", "↵"]),
            ("Workspace picker", &[SUPER, "Tab"]),
            ("All workspaces", &[SUPER, "O"]),
            ("Go to workspace", &[SUPER, "1–9"]),
            ("Send to workspace", &[SUPER, "⇧", "1–9"]),
            ("Previous / next workspace", &["3-finger swipe"]),
            ("Scratchpad", &[SUPER, "−"]),
        ],
    },
    Group {
        title: "Layouts and window size",
        icon: "grid",
        keys: &[
            ("Layout picker", &[SUPER, "\\"]),
            ("Next / previous layout", &[SUPER, "]  ["]),
            ("Wider / narrower (moves the side divider)", &[SUPER, "Ctrl", "→  ←"]),
            ("Taller / shorter (moves the divider below)", &[SUPER, "Ctrl", "↓  ↑"]),
            ("Resize mode (arrows, then Esc)", &[SUPER, "R"]),
            ("Fullscreen", &[SUPER, "F"]),
            ("Float / tile (tiled again = main window)", &[SUPER, "⇧", "Space"]),
        ],
    },
    Group {
        title: "System",
        icon: "settings",
        keys: &[
            ("This cheat sheet", &[SUPER, "/"]),
            ("Clipboard history", &[SUPER, "V"]),
            ("Appearance strip", &[SUPER, "⇧", "T"]),
            ("Lock screen", &[SUPER, "Esc"]),
            ("Log out / power", &[SUPER, "⇧", "E"]),
            ("Reload config", &[SUPER, "⇧", "C"]),
            ("Screenshot tool", &["Print"]),
            ("Screenshot tool (no Print key)", &[SUPER, "⇧", "S"]),
            ("Screenshot screen to Pictures", &["⇧", "Print"]),
        ],
    },
];
