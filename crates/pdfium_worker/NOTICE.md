# Vendored copy of kkpdf-zed

This crate started as a vendored copy of [kk376/kkpdf-zed](https://github.com/kk376/kkpdf-zed)
at commit `e4961e59595dcd8a91fe6dafbd5317fba906d771`, used under its Apache-2.0 OR GPL-3.0-or-later license.

Changes made for zed-with-pdf-viewer:

- Renamed from `kkpdf-zed` to `pdfium_worker`.
- `src/pdfium_worker.rs` (new, was `src/worker.rs`): a dedicated Pdfium thread that keeps documents parsed in memory and renders page tiles on demand, newest request first, with cancellation.
  It also holds `PageDimensions` (from `src/document.rs`) and the PDF header check (from `src/pdfium/mod.rs`).
- `src/loader.rs` (was `src/pdfium/loader.rs`): libraries bundled with the application (next to the executable, in `lib/`, or in a macOS bundle's `Contents/Frameworks`) take precedence over system-wide copies.
  It still looks in `~/.local/share/kkpdf-zed/lib`, where existing setups keep their Pdfium library.
- `tests/worker_tests.rs` (new): integration tests for the worker against the real Pdfium library.
- Removed everything the viewer doesn't use: the original view, cache, rasterizer, settings, file watcher, toolbar, text and link extraction, the example and its tests, the download script, and the original README and security policy.
