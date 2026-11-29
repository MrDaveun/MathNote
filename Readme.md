# MathNote

An informal math notepad written in Rust with [`eframe` / `egui`](https://github.com/emilk/egui), targeting **Windows, Linux and macOS**: type equations quickly with keyboard shortcuts, plot functions, run basic symbolic computation and sketch next to your math.

> ## Please read first
>
> - **Experimental.** This project is a work in progress and may not build or run correctly yet. Expect bugs.
> - **Not a 1:1 port.** MathNote is an independent reimplementation *inspired by* the workflow of Math-o-mir (by Danijel Gorupec). Behavior, interface and file-format support differ and are incomplete.
> - **Not affiliated** with, or endorsed by, the authors of Math-o-mir.
> - **Not a clean-room implementation.** The Rust code was written from scratch and does not intentionally include code or assets from Math-o-mir. Still, the project started in a fork of [egrath/Mathomir](https://github.com/egrath/Mathomir) (its history was not carried over to this repository), and the AI tools used here were aware of Math-o-mir's features and file format.
> - **Built with AI.** This is an attempt to migrate/rewrite the idea in Rust using AI: **Claude, Gemini and GPT**. Code is reviewed by running CI, not by a full manual audit.

## Status

| Area | Status |
| --- | --- |
| Expression AST, typing shortcuts, layout engine, rendering | Implemented, still being validated |
| `.mom` XML read/write (native Open/Save dialogs) | Implemented, partial format support, still being validated |
| Function Plotter | Implemented, still being validated |
| Symbolic engine (simplify, differentiate, solve) | Implemented, still being validated |
| Drawing tools, Drawing Box commands, undo/redo | Implemented, still being validated |
| Touch / Pick-up & Carry interaction, math/text typing modes | Planned |

"Still being validated" means the code is written and covered by CI checks, but has not been fully tested by hand in the running app.

## Features

- **Expression editor** with typing shortcuts: `aa` (parentheses), `#` (fraction), `^` (exponent), `_` (subscript), operators and `//` (toggle mode).
- **Layout engine** that measures and arranges the expression tree, with manual rendering through `egui::Painter` for stretchable glyphs (radicals, brackets, integrals).
- **`.mom` files**: reading and writing an XML format modelled on Math-o-mir documents, using `quick-xml`, with round-trip tests. Support is partial.
- **Function Plotter**: up to 3 functions, linear/logarithmic axes (log10 applied manually to data and labels), definite integral readout (`Int=...`), automatic Y fitting and markers for extrema and intersections, built on `egui_plot`.
- **Symbolic engine**: algebraic/numeric simplification, symbolic differentiation and solving linear and quadratic equations, exposed through a context menu (insert below / load into cursor).
- **Drawing**: line, freehand, arrow, ellipse, rectangle and eraser tools, plus a Drawing Box command parser (`line`, `vline`, `rect`, `ellipse`, `move`, colors and strokes), with undo/redo.

## Project layout

```
.
├── crates/
│   ├── core/   # mathnote-core: no GUI dependencies
│   │   └── src/ ast.rs, document.rs, shortcuts.rs, layout.rs,
│   │            mom_xml.rs, plotter.rs, symbolic.rs, drawing.rs
│   └── app/    # mathnote-app: eframe/egui desktop app
│       └── src/ main.rs, renderer.rs, text_measure.rs,
│                plotter_widget.rs, drawing_renderer.rs
├── .github/workflows/ci.yml
├── rust-toolchain.toml
└── Cargo.toml
```

### Design notes

- `mathnote-core` has **no dependency on egui**. Text measurement goes through the `TextMeasure` trait, implemented by `EguiTextMeasure` in the app and by `MockFixedTextMeasure` in tests, so core tests run headless.
- Mathematical glyphs that fonts cannot stretch (radicals, big delimiters, integrals) are drawn manually with `egui::Painter`.
- The plotter uses `egui_plot`; logarithmic scale is not native there, so data and axis labels are transformed manually.

## Build and test

You need a Rust toolchain installed with [rustup](https://rustup.rs). The exact version is pinned in `rust-toolchain.toml` and selected automatically.

```bash
# Format, lint and test (same checks as CI)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Run the desktop app
cargo run -p mathnote-app
```

On Linux, native file dialogs and the windowing stack may need extra system packages. The list of packages installed on Ubuntu is in [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## Continuous integration

GitHub Actions runs formatting, Clippy (warnings are errors) and the test suite on every push and pull request. The workflow can also be started manually. See the workflow file for the current OS matrix.

## Roadmap

1. Get CI green and validate the app by hand on each OS.
2. Core interaction: touch, pick-up & carry, math/text typing modes.
3. Improve `.mom` compatibility using sample files.
4. Broader symbolic support and plotter polish.
5. Release binaries for Windows, Linux and macOS.

## Licensing and fonts

- **License of the new code:** not chosen yet. *(TODO: add a `LICENSE` file. Until one exists, the default is "all rights reserved".)*
- Default interface and math text rendering rely on `egui`'s built-in open-licensed fonts (`Ubuntu-Light.ttf`, Ubuntu Font Licence; `NotoEmoji-Regular.ttf` and `emoji-icon-font.ttf`, SIL OFL / Apache 2.0). Any additional math fonts bundled later must use SIL OFL or a compatible open license and be listed here.

## Contributing

Issues are welcome. For build problems, please paste the first compiler or Clippy errors from the CI log. For behavior bugs, include your OS and the steps to reproduce.

## Credits

- **Math-o-mir**, by Danijel Gorupec: the original idea and workflow this project is inspired by.
- [egrath/Mathomir](https://github.com/egrath/Mathomir): the repository where this project originally started as a fork.
- [`egui` / `eframe`](https://github.com/emilk/egui), [`egui_plot`](https://github.com/emilk/egui_plot), [`quick-xml`](https://github.com/tafia/quick-xml) and [`rfd`](https://github.com/PolyMeilex/rfd).
- Written with the help of Claude, Gemini and GPT.
