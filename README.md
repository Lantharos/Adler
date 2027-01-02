# Adler

Adler is a framework for native desktop apps and shells. The program is Rust, the interface is TSX with signals, laid out with flexbox and grid, drawn on the GPU with Vulkan, and run as an ordinary Wayland client.

```sh
cargo install --git https://github.com/Lantharos/Adler adler-cli
adler new notes
cd notes
adler dev
```

The window shows what you save while it's open, and `adler bundle` packs the app for people to install. [The adler command](https://docs.luft.computer/build/adler/command-line/) has the rest.

Building needs Rust, [Bun](https://bun.sh) and Fontconfig's headers, and running a Vulkan 1.4 driver and a compositor with `linux-dmabuf` 4 and `linux-drm-syncobj`.

## An app

```rust
use adler::{App, State, Topic, command};

/// Every note, newest first.
static NOTES: Topic<[Note]> = Topic::new("notes");

#[command]
fn add(app: App, notes: State<Notes>, text: String) -> adler::Result<Note> {
    let note = notes.add(text)?;
    app.send(&NOTES, &notes.all());
    Ok(note)
}

fn main() -> adler::Result {
    adler::app!()
        .commands(adler::commands![add])
        .topics(adler::topics![NOTES])
        .setup(|app| {
            app.manage(Notes::open(app.data_folder()?)?);
            Ok(())
        })
        .run()
}
```

Adler writes `app/commands.ts` from that, with the types and doc comments, so the interface calls it like any other function:

```tsx
import { For, render } from "@lantharos/adler";
import { add, notes } from "./commands.ts";

render(() => (
  <view class="flex-col gap-2 p-4">
    <view onClick={() => add("Buy oat milk")}>Add</view>
    <For each={() => notes() ?? []} by={(note) => note.id}>
      {(note) => <view>{() => note().text}</view>}
    </For>
  </view>
));
```

`App.toml` has the app's id, name and window, and `build.rs` is one line. [`examples/counter`](examples/counter) is the smallest app there is, and [`examples/notes`](examples/notes) shows commands, topics, state, tasks and files. [`examples/kettle`](examples/kettle) lives in the tray, goes on while its window is closed and sends notifications, and [`examples/editor`](examples/editor) is a small code editor. [Building with Adler](https://docs.luft.computer/build/adler/) covers writing interfaces.

## Working on Adler

Adler shares crates with [Kestrel](https://github.com/Lantharos/Kestrel) and [Sabine](https://github.com/Lantharos/Sabine), and takes them from checkouts next to it.

```sh
git clone https://github.com/Lantharos/Kestrel ../kestrel
git clone https://github.com/Lantharos/Sabine ../sabine
bun install
cargo run -p counter
```

The test of what `adler new` makes needs [Kontur](https://github.com/Lantharos/Kontur) there too, with its packages installed by `bun install`.

| Path | Holds |
| --- | --- |
| `crates/adler` | What apps are written with: commands, topics, state, launches, windows that come back and what the desktop offers |
| `crates/adler-macros` | `#[command]` and `#[data]` |
| `crates/adler-build` | Building an app's interface and messages from its build script |
| `crates/adler-cli` | The `adler` command, which makes, runs, checks and packs apps |
| `crates/adler-shell` | A window or desktop surface, its scene and the loop that draws it, for desktop shells |
| `crates/adler-scene` | The node tree, its style and layout |
| `crates/adler-edit` | Documents of any length and the view people edit them in |
| `crates/adler-text` | Text shaping, layout and the glyph atlas |
| `crates/adler-engine` | Starts V8 and runs its tasks on a program's own loop |
| `crates/adler-script` | The V8 runtime for interfaces written in TSX |
| `crates/adler-apps` | Finding, describing and launching installed apps, usable without the runtime |
| `crates/adler-scopes` | Starting and stopping systemd scopes, one for each launched app |
| `crates/adler-render` | The Vulkan renderer |
| `crates/adler-wayland` | Wayland windows, layer-shell surfaces, input and buffer sharing |
| `interface` | `@lantharos/adler`, the TSX side |
| `examples` | `counter`, `notes`, `kettle` and `editor` as apps, and `hello` without an interface in TSX |

## License

MIT or Apache 2.0, at your choice.
