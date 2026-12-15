# Adler

Adler is a framework for native desktop shells and apps. Interfaces are laid out with flexbox and grid, drawn on the GPU with Vulkan, and run as ordinary Wayland clients.

| Crate | What it is |
| --- | --- |
| `adler` | Apps: a window, a scene and the loop that draws it when something changes |
| `adler-scene` | The node tree, its visual style and layout |
| `adler-text` | Text shaping and layout, and the glyph atlas |
| `adler-script` | The V8 runtime that runs interfaces written in TSX |
| `adler-render` | The Vulkan renderer, which redraws only what changed |
| `adler-wayland` | Wayland windows and layer-shell surfaces, the window list, input and buffer sharing |

Interfaces are written in TSX with signals, using `@lantharos/adler` from `packages/adler`. Static `class` names and `tw("…")` calls are compiled from Tailwind at build time, and `glass` blurs what is behind a node where the compositor offers it. `<image>` shows PNG, JPEG, WebP and SVG files, and `tint`, or a `tint-` class that hover variants can change, recolours symbolic icons. `truncate` keeps text on one line and ends it with an ellipsis, `tracking-[…em]` spaces letters and `tabular-nums` gives digits equal widths, `<For>` keeps a node for each item of a list by key, so only items that come and go are built or removed, and `overflow-hidden` clips a node's children to its bounds, rounded corners included. Nodes take clicks, drags with their release velocity, wheel scrolling, right-clicks and hover through `onClick`, `onDrag`, `onScroll`, `onMenu` and `onHover`, files dragged from other apps through `onFiles`, `givesFiles` lets them be dragged out to other apps as files, with their icon under the pointer, and a finger on a touchscreen clicks and drags like the pointer. `onLayout` reports the size they were laid out at. Emoji come in colour, from bitmap and COLR fonts, and `font-emoji` sets text in the emoji font.

Nodes move on springs. Tailwind's `hover:`, `active:`, `group-hover:` and `group-active:` variants animate translation, scale, rotation and opacity, and fade background and border colours; `ease-` picks how a node settles, from snappy to a gentle arrival, a smooth glide without overshoot or one that follows a finger without lag, `starting:` sets where a node comes in from, `squeeze` presses a node in by whole pixels, and nodes sharing a `layoutId` slide from one place to the next. A style's `settleDuration` stretches its spring to that many milliseconds, for slow fades.

Theme colours can come in a light and a dark tone. `setScheme` picks which one shows, and every node using such a colour follows it.

An app can be a window, a layer-shell surface such as a panel or wallpaper, which `hideLayer` takes off the screen and `showLayer` brings back at a new size, exclusive zone and margin, or a lock screen, which locks the session through `ext-session-lock-v1` until it calls `quit()`. A lock screen that crashes leaves the session locked, and one started with `LOCK_READY_FD` set writes a line to that descriptor once the session is locked. `revealSession()` shows the session behind it, so it can fade away before quitting. `outputs()` lists the displays with their connector names and descriptions, and a `<cover output={id}>` fills another display with its content, as the lock surface there or, for a layer-shell app, a copy placed the same way. Shells can ask for the list of open windows, which `toplevels()` gives as a signal with each app's name and icon, the icon the window set for itself in `windowIcon`, `urgent` while a window waits for attention, and the `identifier` capture tools know it by, and act on them with `controlToplevel`. A `<decoration toplevel={id}>` becomes that window's title bar when the compositor draws its decorations: dragging it moves the window, double-clicking it maximizes it, `onMenu` gets right-clicks with where they landed, and popups inside it open from the title bar. For a window that draws its own title bar it lays out at zero height and draws nothing, and `onMenu` gets the window menu the app asks for. A shell button that names windows in `represents` tells the compositor where they minimize to. A `<preview toplevel={id}>` shows that window's live picture, scaled down to fit the node, where the compositor draws windows into shell surfaces. A `<popup>` inside a node opens as its own surface next to it, such as a menu. It springs to its new size when its content changes, and `onClose` runs when the compositor dismisses it. The popup stays on screen until the app removes it, so it can animate out first, and `grab={false}` keeps it from taking the keyboard and pointer, such as for notification banners. `screen()` gives the size of the output the app is on, and `shortcut()` binds keys that work wherever the focus is, such as Super on its own, where the compositor lets shells bind them, with `lockScreen` also while the session is locked, and with `repeats` again while they're held. `pressed` gets the output the pointer was on, and `lockKeys()` follows Caps Lock and Num Lock. `onModifiers` tells which modifier keys are held while the app has the keyboard. Shells see the keyboard layouts picked in Settings through `inputSources()`, with the one in use, and switch to another with `activateInputSource`. `idle(ms, { idled, resumed })` tells when the person has been away that long and when they come back. Windows of Steam games, whose app id is `steam_app_<id>`, get the game's name and icon from the Steam library, saved as a desktop entry so other apps find them too. Apps can also read desktop entries with `apps()`, launch them, with files for those whose `opensFiles` is set, start programs, run timers, and exchange data with Rust through feeds: feeds publish topics, and `post` sends a value back to them.

## Try it

Building needs Rust 1.99 and a Vulkan 1.4 driver. Adler hands its frames to the compositor as dmabufs with explicit sync, so the compositor needs `linux-dmabuf` 4 and `linux-drm-syncobj`.

```sh
cargo run -p hello
bun install && cargo run -p counter
```

`counter` is written in TSX and needs Bun to build.
