<div align="center">

<img src="docs/brand/header-iris.png" alt="nimbo" width="600" />

**A desktop UI toolkit for Rust with almost no dependencies**

[<img src="https://badges.ws/crates/v/nimbo" alt="version" />](https://crates.io/crates/nimbo)
[<img src="https://badges.ws/crates/docs/nimbo" alt="docs" />](https://docs.rs/nimbo)
[<img src="https://badges.ws/github/license/vladkens/nimbo" alt="license" />](https://github.com/vladkens/nimbo/blob/main/LICENSE)
[<img src="https://badges.ws/badge/follow-@uid127-black" alt="follow @uid127" />](https://x.com/uid127)

</div>

nimbo depends on nothing but the system's own bindings: 14 crates on macOS, 2 on Windows and
none on Linux, where other Rust toolkits pull 150 to 500. It draws every widget itself, on the
CPU, over the system's window, input and text. A counter app builds from scratch in 11 seconds
into a 1.8 MB binary.

```sh
cargo add nimbo
cargo run --release --example gallery   # in a clone: every building block beside SwiftUI's
```

<div align="center">
  <img src="docs/settings.png" alt="a settings window drawn by nimbo on macOS" width="700" />
</div>

## 🌟 Features

- 📦 **No dependencies but the system's**: objc2 on macOS, windows-sys on Windows, none on Linux
- 🖌️ **One look on three systems**, measured from macOS System Settings, light and dark
- 🔤 **The system's text**: CoreText, DirectWrite, FreeType with HarfBuzz; emoji, input methods
- 🖥️ **A CPU renderer**: no GPU, shaders or drivers; an idle window draws nothing
- 🧩 Widgets as headless behaviours plus a theme, or your own look over the same behaviour
- ♿ Screen readers: VoiceOver on macOS, UI Automation (Narrator, NVDA) on Windows
- 🛎️ Tray and HUD apps: a tray menu, global hotkeys, launch at login, a paste into other apps
- 📂 Files, drag and drop, images on the clipboard, the keychain, alerts, a badge on the icon
- 🌐 Translations with `t!` and `tn!` from one TOML file, every language side by side, plurals included
- 🧪 A headless harness: tests click, type and check pixels without a window, in parallel

Requires macOS 11, Windows 10 or Linux with GTK 3, on Wayland or X11; GTK loads at run time.

## 📥 Installation

```sh
cargo add nimbo
```

<details>
<summary>Per system</summary>

- **macOS** 11 or later, rustc's default deployment target, so an app sets none.
- **Windows**: `#![cfg_attr(windows, windows_subsystem = "windows")]` in `main.rs`, so no console
  opens with the window.
- **Linux**: GTK 3 at run time. Overlays on Wayland need `libgtk-layer-shell`, the tray icon a
  panel with StatusNotifierItems, file panels, hotkeys and a paste on Wayland the portals.

</details>

## 🚀 Usage

An app builds its frame in `view` from its state, and reads clicks where it builds the buttons:

```rust
use nimbo::{App, AppInfo, Config, Font, Main, Style, TextStyle, Ui, grow};

#[derive(Default)]
struct Counter {
  count: i64,
}

impl App for Counter {
  fn view(&mut self, ui: &mut Ui) {
    let t = ui.theme();
    ui.col(Style::new().w(grow()).h(grow()).center().gap(16.0).bg(t.bg()), |ui| {
      ui.text(self.count, TextStyle::new(Font::ui(48.0), t.text()));
      if ui.button("Add one").clicked {
        self.count += 1;
      }
    });
  }
}

fn main() {
  nimbo::app(AppInfo::new("com.example.counter", "Counter"), |main| {
    let cfg = Config::new("Counter", 320.0, 240.0);
    main.open(&cfg, Counter::default()).on_close(Main::quit);
  });
}
```

The design is in the [docs](https://docs.rs/nimbo); every building block beside its SwiftUI
counterpart, with a picture, in [docs/api.md](docs/api.md); more in [examples](examples).

## ⚖️ Compared to other toolkits

Other Rust toolkits bring a windowing crate, a GPU or web stack and a text engine of their own,
so even a counter pulls 150 to 500 crates. nimbo takes the Sublime Text way: a small UI drawn by
itself over what the system already has. It grew out of
[wavo-app](https://github.com/vladkens/wavo-app), a dictation app that wanted little memory and
one process.

The same counter in each, built and run on macOS:

| | Crates macOS / Win / Linux | Build, s | Binary, MB | First frame, ms | Memory, MB |
|---|---:|---:|---:|---:|---:|
| **nimbo** | **15 / 3 / 1** | **11** | **1.8** | **157** | **18** |
| iced | 149 / 153 / 229 | 26 | 8.2 | 183 | 51 |
| Tauri | 203 / 208 / 236 | 34 | 6.7 | 484 | 56 |
| egui | 176 / 174 / 274 | 39 | 11.3 | 222 | 61 |
| Xilem | 220 / 226 / 316 | 41 | 10.2 | 236 | 231 |
| Slint | 246 / 239 / 334 | 50 | 11.3 | 345 | 30 |
| GPUI | 268 / 251 / 310 | 61 | 7.8 | – | 61 |
| GPUI Kit | 387 / 362 / 499 | 111 | 16.2 | 186 | 46 |

All of nimbo is **51k lines of code** you can read, 25k of them the systems' layers (macOS 7k,
Windows 8k, Linux 10k), with 32k of tests. Versions, the method, features and OS integration, Qt
and SwiftUI: [docs/compare.md](docs/compare.md). How it was built, by agents in a month:
[Wanted a Dictation App, Got Three Libraries](https://vladkens.me/wavo-agents/).

## 🤝 Contributing

Pull requests are welcome, including ones made with agents: point yours at [AGENTS.md](AGENTS.md).

## 📝 License

Distributed under the [MIT License](LICENSE). DirectWrite's gamma ratios come from
[dwrite-hlsl](https://github.com/lhecker/dwrite-hlsl) (MIT).
