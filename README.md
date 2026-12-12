# Adler

Adler is a framework for native desktop shells and apps. Interfaces are laid out with flexbox and grid, drawn on the GPU with Vulkan, and run as ordinary Wayland clients.

| Crate | What it is |
| --- | --- |
| `adler` | Apps: a window, a scene and the loop that draws it when something changes |
| `adler-scene` | The node tree, its visual style and layout |
| `adler-text` | Text shaping and layout, and the glyph atlas |
| `adler-script` | The V8 runtime that runs interfaces written in TSX |
| `adler-render` | The Vulkan renderer, which redraws only what changed |
| `adler-wayland` | Wayland windows, input and buffer sharing |

Interfaces are written in TSX with signals, using `@lantharos/adler` from `packages/adler`. Static `class` names are compiled from Tailwind at build time, and `glass` blurs what is behind a node where the compositor offers it.

## Try it

Building needs Rust 1.99 and a Vulkan 1.4 driver. Adler hands its frames to the compositor as dmabufs with explicit sync, so the compositor needs `linux-dmabuf` 4 and `linux-drm-syncobj`.

```sh
cargo run -p hello
bun install && cargo run -p counter
```

`counter` is written in TSX and needs Bun to build.
