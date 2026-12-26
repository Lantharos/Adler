# Adler

Adler is a framework for native desktop shells and apps. Interfaces are written in TSX with signals, laid out with flexbox and grid, drawn on the GPU with Vulkan, and run as ordinary Wayland clients.

## Try it

Building needs Rust, Bun and a Vulkan 1.4 driver, and a compositor with `linux-dmabuf` 4 and `linux-drm-syncobj`. Adler takes its Wayland protocols from a checkout of [Kestrel](https://github.com/Lantharos/Kestrel) next to it.

```sh
git clone https://github.com/Lantharos/Kestrel ../kestrel
cargo run -p hello
bun install && cargo run -p counter
```

[Building with Adler](https://docs.luft.computer/build/adler/) covers writing interfaces with it.

## Layout

| Path | Holds |
| --- | --- |
| `crates/adler` | Apps: a window, a scene and the loop that draws it when something changes |
| `crates/adler-scene` | The node tree, its style and layout |
| `crates/adler-text` | Text shaping, layout and the glyph atlas |
| `crates/adler-engine` | Starts V8 and runs its tasks on a program's own loop |
| `crates/adler-script` | The V8 runtime for interfaces written in TSX |
| `crates/adler-apps` | Finding, describing and launching installed apps, usable without the runtime |
| `crates/adler-scopes` | Starting and stopping systemd scopes, one for each launched app |
| `crates/adler-render` | The Vulkan renderer |
| `crates/adler-wayland` | Wayland windows, layer-shell surfaces, input and buffer sharing |
| `packages/adler` | `@lantharos/adler`, the TSX side |
| `examples` | `hello` in Rust and `counter` in TSX |

## License

MIT or Apache 2.0, at your choice.
