<div align="center">

<img src="docs/brand/header-iris.png" alt="nimbo" width="600" />

**A small, fast, custom-drawn desktop UI toolkit for Rust**

[<img src="https://badges.ws/crates/v/nimbo" alt="version" />](https://crates.io/crates/nimbo)
[<img src="https://badges.ws/crates/docs/nimbo" alt="docs" />](https://docs.rs/nimbo)
[<img src="https://badges.ws/github/license/vladkens/nimbo" alt="license" />](https://github.com/vladkens/nimbo/blob/main/LICENSE)
[<img src="https://badges.ws/badge/follow-@uid127-black" alt="follow @uid127" />](https://x.com/uid127)

</div>

nimbo draws every widget itself, on the CPU, over a thin native layer for the window, the input
and the text. The look follows macOS System Settings on all three systems. A settings window, a
tray app or a HUD takes a few hundred lines and builds from scratch in about 10 seconds.

```sh
cargo add nimbo
cargo run --release --example gallery   # in a clone: every building block beside SwiftUI's
```

<div align="center">
  <img src="docs/settings.png" alt="a settings window drawn by nimbo on macOS" width="700" />
</div>

## 🌟 Features

- 🖌️ **One look on three systems**, measured from macOS System Settings, light and dark
- 🔤 **The system's text**: CoreText, DirectWrite, FreeType with HarfBuzz; emoji, input methods
- 🖥️ **A CPU renderer**: no GPU, shaders or drivers; an idle window draws nothing
- 🧩 Widgets as headless behaviours plus a theme, or your own look over the same behaviour
- ♿ Screen readers: VoiceOver on macOS, UI Automation (Narrator, NVDA) on Windows
- 🛎️ Tray and HUD apps: a tray menu, global hotkeys, launch at login, a paste into other apps
- 📂 Files, drag and drop, images on the clipboard, the keychain, alerts, a badge on the icon
- 🌐 Translations from gettext `.po` catalogs with `t!` and `tn!`, plural forms included
- 🧪 A headless harness: tests click, type and check pixels without a window, in parallel
- 📦 **14 crates on macOS, 2 on Windows, none on Linux**: GTK is loaded at run time

Requires macOS 11, Windows 10 or Linux with GTK 3, on Wayland or X11.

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
use nimbo::{App, AppInfo, Config, Font, Main, Style, TextStyle, Ui};

#[derive(Default)]
struct Counter {
  count: i64,
}

impl App for Counter {
  fn view(&mut self, ui: &mut Ui) {
    let t = ui.theme();
    ui.col(Style::new().grow().center().gap(16.0).bg(t.bg()), |ui| {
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

## ⚖️ Compared to Tauri, GPUI and egui

nimbo grew out of [wavo-app](https://github.com/vladkens/wavo-app), a dictation app that wanted
little memory, a fast reaction and one process. Tauri took 565 MB at idle; GPUI brought 465
crates and slow rebuilds; egui was light but hard to make look native. nimbo takes the Sublime
Text way: a small UI drawn by itself over the system's window, input and text. How it was built,
by agents in a month: [Wanted a Dictation App, Got Three Libraries](https://vladkens.me/wavo-agents/).

## 🤝 Contributing

Pull requests are welcome, including ones made with agents: point yours at [agents.md](agents.md).

## 📝 License

Distributed under the [MIT License](LICENSE). DirectWrite's gamma ratios come from
[dwrite-hlsl](https://github.com/lhecker/dwrite-hlsl) (MIT).
