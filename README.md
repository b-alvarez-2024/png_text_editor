# PNG `tEXt` Editor

A lightweight desktop GUI utility written in Rust to inspect, add, edit, and remove `tEXt` metadata chunks in PNG files without re-encoding or altering the image pixel data (`IDAT`).

Built with [`eframe`](https://github.com/emilk/egui/tree/master/crates/eframe) / [`egui`](https://github.com/emilk/egui) and [`rfd`](https://github.com/PolyMeilex/rfd), with custom binary PNG chunk parsing and ISO 3309 CRC-32 checksum calculation.

## Features

- **Lossless metadata editing:** Rebuilds the PNG structure while keeping original image chunks (`IHDR`, `IDAT`, etc.) untouched and recalculating valid CRC-32 checksums.
- **View, add, edit, and delete `tEXt` chunks:** Useful for inspecting or restoring metadata embedded in PNGs (such as ComfyUI `prompt` or `workflow` JSON payloads).
- **Drag-and-drop & file dialogs:** Drop any `.png` file directly onto the window or load/save via native OS file dialogs.
- **Clipboard integration:** One-click copy for any chunk value plus standard `Ctrl+C` / `Ctrl+V` editing.
- **Latin-1 validation:** Verifies that keys (1–79 chars) and text values conform to the PNG `tEXt` ISO-8859-1 specification before writing.
- **No console window in release builds:** Uses `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` so release executables on Windows launch cleanly without a command prompt window.
- **Standalone binary:** Compiles into a single self-contained executable with no external runtime dependencies.

## Building from Source

Requires the [Rust toolchain](https://www.rust-lang.org/tools/install) (`cargo` and `rustc`).

```bash
git clone [https://github.com/b-alvarez-2024/png_text_editor.git](https://github.com/b-alvarez-2024/png_text_editor.git)
cd png_text_editor
cargo build --release
```

The compiled binary will be generated at `target/release/png_text_editor.exe` (on Windows) or `target/release/png_text_editor`.

## Usage

1. Launch `png_text_editor.exe`.
2. Drag and drop a `.png` file into the window or click **Cargar PNG...**.
3. Inspect existing `tEXt` entries, edit keys or values directly, copy any value with **Copiar texto**, or remove entries with **Eliminar**.
4. To add a new `tEXt` chunk, fill in **Clave** and **Texto** under **Añadir nuevo tEXt** and click **Añadir**.
5. Click **Guardar** to overwrite the current file or **Guardar como...** to save a new copy.

## License

This project is open source. Feel free to use, modify, and distribute it.