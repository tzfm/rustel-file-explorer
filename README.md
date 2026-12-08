# rustel-file-explorer

A 3-pane modal file explorer for [Ratatui](https://ratatui.rs/) and [Crossterm](https://github.com/crossterm-rs/crossterm).

Made for [Rustel](https://github.com/tzfm/rustel), with defaults ready for audio/live-coding sets, while keeping the sidebar, project detection, previews, filters, and theme colors easy to swap out for any other terminal app.

![rustel-file-explorer](docs/demo.gif)

## Try it

```sh
cargo run --example demo -- .
```

## Install

```toml
[dependencies]
rustel-file-explorer = { git = "https://github.com/tzfm/rustel-file-explorer" }
```

## What's in it

- **Three panes**: sidebar places (Finder favorites on macOS, Quick Access on Windows, GTK/KDE places on Linux, plus your own pinned folders), file list, and preview pane. Collapses cleanly on narrow terminals.
- **Mouse and keyboard**: single-click to select, double-click a folder to enter it, double-click a file to open it, scroll wheel, draggable scrollbar, mouse Back/Forward buttons, plus Vim-style navigation (`j/k/h/l`, `/`, `Ctrl+L`, `Tab`, `m`/`v`, `?` for shortcuts, `Esc`).
- **Live previews**: folder contents, text files, last-modified dates (checks child files inside project folders too), horizontal and vertical scrolling (trackpad, `Shift+Wheel`, keyboard, or draggable scrollbars, plus `w` to toggle word-wrap), scroll indicators, drag-to-select + copy, optional waveforms, and manual-only `Space` audio audition.
- **Non-blocking**: directory reads and previews run on background threads so scrolling never freezes the UI.
- **Plain ASCII mode**: set `unicode_symbols = false` for Windows `conhost.exe` or terminals without full Unicode font coverage.

## Customizing for your own app

Implement `PlaceProvider`, `BundleDetector`, or `PreviewProvider`, and pass them into `ExplorerConfig`:

```rust
use std::path::PathBuf;
use std::sync::Arc;
use rustel_file_explorer::{
    ExplorerConfig, ExplorerMode, ExplorerState, ManifestBundleDetector,
};

let cfg = ExplorerConfig::new(
    "Open Project",
    "Open",
    ExplorerMode::OpenSet,
    PathBuf::from("."),
)
.with_app_section_label("WORKSPACE")
.with_bundle_detector(Arc::new(ManifestBundleDetector::new(["Cargo.toml"], ["rs"])));

let state = ExplorerState::open(cfg);
```

Other modes: `OpenFile`, `SaveAs` (with format picker, `+ New Folder`, and overwrite confirm), `ImportSample` (multi-select), and `SelectFolder`. You can also pass `virtual_entries` to open a custom list like "Open Recent" with full previews.

## License

MIT or Apache-2.0.
