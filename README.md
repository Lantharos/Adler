# Adler

Adler is a framework for native desktop shells and apps. Interfaces are laid out with flexbox and grid, drawn on the GPU with Vulkan, and run as ordinary Wayland clients.

| Crate | What it is |
| --- | --- |
| `adler` | Apps: a window, a scene and the loop that draws it when something changes |
| `adler-scene` | The node tree, its visual style and layout |
| `adler-text` | Text shaping and layout, and the glyph atlas |
| `adler-render` | The Vulkan renderer |
| `adler-wayland` | Wayland windows with fractional scaling |

## Try it

Building needs Rust 1.99 and a Vulkan 1.3 driver.

```sh
cargo run -p hello
```
