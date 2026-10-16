# Zed with PDF Viewer

[Zed](https://zed.dev), the fast collaborative code editor, with a built-in PDF viewer.

Zed opens images but not PDFs, so papers, exam sheets, datasheets, LaTeX and Typst output all had to live in a separate app.
This fork adds a native PDF tab to Zed.
Pages render with Google's Pdfium engine on a background thread, so scrolling and zooming stay smooth even in long documents.

It tracks upstream Zed: new stable Zed releases are brought in, tested, and published here as new builds.

> This is an unofficial community fork.
> It is not affiliated with or endorsed by Zed Industries.
> For anything not related to PDFs, use [zed-industries/zed](https://github.com/zed-industries/zed).

## Features

- Opens `.pdf` files from the project panel, the file finder, or the command line like any other file.
- Works in remote projects over SSH, WSL and containers: PDFs on the remote machine open, live reload and come back after a restart like local ones.
- Continuous scrolling with sharp text at any zoom level, including Retina displays.
- Zoom with Cmd + scroll, trackpad pinch, or the toolbar, from 10% to 1600%, anchored at the cursor.
- Fit width, fit page, and actual size modes.
- Page navigation: previous and next page buttons, arrow keys, Page Up and Page Down, Space, and jumping to a typed page number (Ctrl+G).
- Live reload: when the PDF changes on disk, for example after LaTeX or Typst recompiles it, the view updates in place and keeps your position.
- Drag to pan, split panes, and session restore of the page and zoom you were at.
- Pages always show the document's original colors.

## Install on macOS

1. Download the `aarch64` DMG from the [latest release](https://github.com/TendonT52/zed-with-pdf-viewer/releases/latest). The fork supports Macs with Apple Silicon only.
2. Open the DMG and drag **Zed with PDF Viewer** into Applications.
3. The app is not notarized by Apple, so on first launch macOS says it "could not verify" the app.
   Click **Done** (not Move to Trash), then either:
   - open System Settings, Privacy & Security, scroll down and click **Open Anyway**, or
   - run this once in Terminal:

     ```bash
     xattr -dr com.apple.quarantine "/Applications/Zed with PDF Viewer.app"
     ```

     If it prints "Operation not permitted", macOS is asking for permission to modify apps: allow your terminal under System Settings, Privacy & Security, App Management (or accept the prompt), then run it again.

The app installs next to the official Zed and does not replace it.
Both share your settings, keymaps, themes and extensions in `~/.config/zed`.

From 1.24.4-pdf.1 on, the app updates itself from this repository's releases: when a new one is out it downloads it and offers **Restart to update**, like official Zed.
Remote projects over SSH, WSL and containers work as in official Zed: the app installs the remote server built with its own release on the remote machine, and a newer one after each update.
Releases before 1.24.4-pdf.1 have to be replaced by hand once.

## Keyboard shortcuts

| Action | macOS | Linux and Windows |
| --- | --- | --- |
| Zoom in and out | Cmd + = and Cmd + - | Ctrl + = and Ctrl + - |
| Fit width | Cmd + 0 | Ctrl + 0 |
| Actual size | Cmd + 1 | Ctrl + 1 |
| Fit page | Cmd + Shift + 0 | Ctrl + Shift + 0 |
| Previous and next page | Left and Right | Left and Right |
| First and last page | Home and End, Cmd + Up and Cmd + Down | Home and End, Ctrl + Home and Ctrl + End |
| Go to page | Ctrl + G | Ctrl + G |
| Scroll | Up, Down, Page Up, Page Down, Space, Shift + Space | Same |

All actions are also in the command palette under `pdf viewer:`.

## Build from source

You need Rust (the version in `rust-toolchain.toml` is installed automatically by rustup) and, on macOS, the Xcode command line tools.

```bash
git clone --branch pdf-viewer https://github.com/TendonT52/zed-with-pdf-viewer.git
cd zed-with-pdf-viewer
script/pdf-viewer/fetch-pdfium
cargo run --features gpui_platform/runtime_shaders
```

`fetch-pdfium` downloads a checksum-verified Pdfium library into `~/.local/share/kkpdf-zed/lib` (named after the engine the fork started from).
`runtime_shaders` is only needed when full Xcode with its Metal compiler is not installed.

To build the macOS app and DMG yourself, run `script/pdf-viewer/bundle-mac`.
The DMG is written to `target/pdf-viewer/`.
`script/pdf-viewer/check` runs the same tests and checks as a release.

The viewer code is cross-platform, but only Apple Silicon Mac builds are published and tested.

## How it stays current with Zed

The fork is upstream Zed plus a small, self-contained set of commits on the `pdf-viewer` branch.
When a new stable Zed release comes out, the PDF viewer commits are replayed onto it, tested, and published as a new build tagged `v<zed version>-pdf.1`.
This is done by hand, so a new build can appear a little after the Zed release it is based on.

Because the branch is rebased onto each release, its history is rewritten.
If you work from a clone, update it with `git fetch && git reset --hard origin/pdf-viewer`.

## Contributing

Bug reports and pull requests are welcome.
Read [crates/pdf_viewer/ARCHITECTURE.md](../crates/pdf_viewer/ARCHITECTURE.md) for how the viewer is wired into Zed and [crates/pdf_viewer/MAINTAINING.md](../crates/pdf_viewer/MAINTAINING.md) for testing, releases and upstream syncs.
Please keep changes inside the PDF viewer crates where possible, so that moving to new Zed releases stays easy.
There is no CI, so run `script/pdf-viewer/check` before opening a pull request.

## Credits and license

- [Zed](https://github.com/zed-industries/zed) by Zed Industries, licensed under GPL-3.0-or-later (see `LICENSE-GPL`), which this fork is distributed under as well.
- The PDF engine is a modified copy of [kkpdf-zed](https://github.com/kk376/kkpdf-zed) by Kushagra Kumar, licensed under Apache-2.0 or GPL-3.0-or-later.
  It lives in `crates/pdfium_worker`; see [crates/pdfium_worker/NOTICE.md](../crates/pdfium_worker/NOTICE.md) for what changed.
- [Pdfium](https://pdfium.googlesource.com/pdfium/) by Google, licensed under BSD-3-Clause and Apache-2.0, via [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) and [pdfium-render](https://github.com/ajrcarey/pdfium-render).
