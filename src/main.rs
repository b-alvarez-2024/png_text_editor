#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::fs;
use std::path::PathBuf;

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

#[derive(Clone)]
struct RawChunk {
    chunk_type: [u8; 4],
    data: Vec<u8>,
}

#[derive(Clone)]
struct TextEntry {
    key: String,
    value: String,
}

/// CRC-32 estándar (ISO 3309 / PNG) sin dependencias externas
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Convierte texto a Latin-1 (ISO-8859-1), estándar de los chunks tEXt en PNG
fn encode_latin1(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        let code = ch as u32;
        if code <= 0xFF {
            out.push(code as u8);
        } else {
            return Err(format!(
                "El carácter '{}' (U+{:04X}) no cabe en Latin-1 (tEXt). Usa solo caracteres Latin-1 o iTXt.",
                ch, code
            ));
        }
    }
    Ok(out)
}

fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn parse_png_chunks(raw: &[u8]) -> Result<Vec<RawChunk>, String> {
    if raw.len() < 8 || raw[..8] != PNG_SIG {
        return Err("El archivo no tiene una cabecera PNG válida.".into());
    }

    let mut pos = 8;
    let mut chunks = Vec::new();

    while pos + 12 <= raw.len() {
        let len = u32::from_be_bytes(raw[pos..pos + 4].try_into().unwrap()) as usize;
        let chunk_type: [u8; 4] = raw[pos + 4..pos + 8].try_into().unwrap();
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len).ok_or("Longitud de chunk inválida.")?;
        let crc_end = data_end.checked_add(4).ok_or("Archivo PNG truncado en CRC.")?;

        if crc_end > raw.len() {
            return Err("El archivo PNG está incompleto o truncado.".into());
        }

        let data = raw[data_start..data_end].to_vec();
        let expected_crc = u32::from_be_bytes(raw[data_end..crc_end].try_into().unwrap());

        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(&chunk_type);
        crc_input.extend_from_slice(&data);
        let actual_crc = crc32(&crc_input);

        if actual_crc != expected_crc {
            return Err(format!(
                "CRC inválido en el chunk '{}' (esperado {:08X}, calculado {:08X}).",
                String::from_utf8_lossy(&chunk_type),
                expected_crc,
                actual_crc
            ));
        }

        chunks.push(RawChunk { chunk_type, data });
        pos = crc_end;

        if &chunk_type == b"IEND" {
            break;
        }
    }

    Ok(chunks)
}

fn extract_text_entries(chunks: &[RawChunk]) -> Vec<TextEntry> {
    let mut entries = Vec::new();
    for ch in chunks {
        if &ch.chunk_type == b"tEXt" {
            if let Some(nul_pos) = ch.data.iter().position(|&b| b == 0) {
                let key = decode_latin1(&ch.data[..nul_pos]);
                let value = decode_latin1(&ch.data[nul_pos + 1..]);
                entries.push(TextEntry { key, value });
            }
        }
    }
    entries
}

fn build_png_with_text(base_chunks: &[RawChunk], entries: &[TextEntry]) -> Result<Vec<u8>, String> {
    let mut new_text_chunks = Vec::with_capacity(entries.len());
    for entry in entries {
        let key_trimmed = entry.key.trim();
        if key_trimmed.is_empty() || key_trimmed.len() > 79 {
            return Err("Cada clave tEXt debe tener entre 1 y 79 caracteres.".into());
        }
        let key_bytes = encode_latin1(key_trimmed)?;
        let val_bytes = encode_latin1(&entry.value)?;

        let mut payload = Vec::with_capacity(key_bytes.len() + 1 + val_bytes.len());
        payload.extend_from_slice(&key_bytes);
        payload.push(0);
        payload.extend_from_slice(&val_bytes);

        new_text_chunks.push(RawChunk {
            chunk_type: *b"tEXt",
            data: payload,
        });
    }

    let mut out =
        Vec::with_capacity(base_chunks.iter().map(|c| c.data.len() + 12).sum::<usize>() + 64);
    out.extend_from_slice(&PNG_SIG);

    let mut inserted = false;

    for ch in base_chunks {
        if &ch.chunk_type == b"tEXt" {
            continue;
        }

        if !inserted && (&ch.chunk_type == b"IDAT" || &ch.chunk_type == b"IEND") {
            for tc in &new_text_chunks {
                write_chunk(&mut out, &tc.chunk_type, &tc.data)?;
            }
            inserted = true;
        }

        write_chunk(&mut out, &ch.chunk_type, &ch.data)?;
    }

    if !inserted {
        for tc in &new_text_chunks {
            write_chunk(&mut out, &tc.chunk_type, &tc.data)?;
        }
    }

    Ok(out)
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) -> Result<(), String> {
    let len: u32 = u32::try_from(data.len()).map_err(|_| "Chunk demasiado grande.")?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);

    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    let crc = crc32(&crc_input);
    out.extend_from_slice(&crc.to_be_bytes());

    Ok(())
}

struct PngTextApp {
    current_path: Option<PathBuf>,
    chunks: Vec<RawChunk>,
    entries: Vec<TextEntry>,
    new_key: String,
    new_value: String,
    status_msg: String,
    is_error: bool,
}

impl Default for PngTextApp {
    fn default() -> Self {
        Self {
            current_path: None,
            chunks: Vec::new(),
            entries: Vec::new(),
            new_key: String::new(),
            new_value: String::new(),
            status_msg: "Carga o arrastra un archivo PNG para ver o editar sus chunks tEXt.".into(),
            is_error: false,
        }
    }
}

impl PngTextApp {
    fn set_ok(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.is_error = false;
    }

    fn set_err(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.is_error = true;
    }

    fn load_file(&mut self, path: PathBuf) {
        match fs::read(&path) {
            Ok(bytes) => match parse_png_chunks(&bytes) {
                Ok(parsed) => {
                    let text_entries = extract_text_entries(&parsed);
                    let count = text_entries.len();
                    self.entries = text_entries;
                    self.chunks = parsed;
                    self.current_path = Some(path.clone());
                    self.set_ok(format!(
                        "Cargado: {} ({} chunk(s) tEXt encontrados)",
                        path.display(),
                        count
                    ));
                }
                Err(e) => self.set_err(e),
            },
            Err(e) => self.set_err(format!("Error al leer el archivo: {}", e)),
        }
    }

    fn save_to_path(&mut self, target_path: PathBuf) {
        if self.chunks.is_empty() {
            self.set_err("No hay ningún PNG cargado.");
            return;
        }

        match build_png_with_text(&self.chunks, &self.entries) {
            Ok(new_bytes) => match fs::write(&target_path, &new_bytes) {
                Ok(()) => {
                    if let Ok(reparsed) = parse_png_chunks(&new_bytes) {
                        self.chunks = reparsed;
                    }
                    self.current_path = Some(target_path.clone());
                    self.set_ok(format!("Guardado correctamente en: {}", target_path.display()));
                }
                Err(e) => self.set_err(format!("Error al escribir el archivo: {}", e)),
            },
            Err(e) => self.set_err(e),
        }
    }

    fn handle_drag_and_drop(&mut self, ctx: &egui::Context) -> bool {
        let (hovered_count, dropped_paths) = ctx.input(|i| {
            let hovered = i.raw.hovered_files.len();
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect();
            (hovered, dropped)
        });

        if let Some(path) = dropped_paths.into_iter().next() {
            self.load_file(path);
        }

        if hovered_count > 0 {
            egui::Area::new(egui::Id::new("drop_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    egui::Frame::window(ui.style())
                        .fill(egui::Color32::from_rgba_unmultiplied(25, 35, 45, 235))
                        .stroke(egui::Stroke::new(
                            2.0_f32,
                            egui::Color32::from_rgb(100, 180, 255),
                        ))
                        .inner_margin(egui::Margin::same(24.0))
                        .show(ui, |ui| {
                            ui.heading("Suelta el archivo PNG para cargarlo");
                        });
                });
            return true;
        }

        false
    }
}

impl eframe::App for PngTextApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let is_hovering_file = self.handle_drag_and_drop(ctx);

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Cargar PNG...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PNG", &["png"])
                        .pick_file()
                    {
                        self.load_file(path);
                    }
                }

                let has_file = !self.chunks.is_empty();

                if ui.add_enabled(has_file, egui::Button::new("Guardar")).clicked() {
                    if let Some(path) = self.current_path.clone() {
                        self.save_to_path(path);
                    }
                }

                if ui
                    .add_enabled(has_file, egui::Button::new("Guardar como..."))
                    .clicked()
                {
                    let default_name = self
                        .current_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("salida.png")
                        .to_string();

                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PNG", &["png"])
                        .set_file_name(&default_name)
                        .save_file()
                    {
                        self.save_to_path(path);
                    }
                }

                ui.separator();

                match &self.current_path {
                    Some(p) => {
                        ui.label(format!("Archivo: {}", p.display()));
                    }
                    None => {
                        ui.label("Ningún archivo cargado");
                    }
                }
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            let color = if self.is_error {
                egui::Color32::from_rgb(220, 80, 80)
            } else {
                egui::Color32::from_rgb(130, 200, 140)
            };
            ui.colored_label(color, &self.status_msg);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if is_hovering_file {
                ui.disable();
            }

            ui.heading("Chunks tEXt del PNG");
            ui.label(
                "Arrastra un PNG aquí o usa \"Cargar PNG...\". Copiar/pegar: Ctrl+C / Ctrl+V.",
            );
            ui.separator();

            if self.chunks.is_empty() {
                ui.label("Arrastra un archivo PNG sobre la ventana o pulsa \"Cargar PNG...\".");
                return;
            }

            ui.group(|ui| {
                ui.strong("Añadir nuevo tEXt");
                ui.horizontal(|ui| {
                    ui.label("Clave:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_key)
                            .hint_text("ej. prompt, workflow, author")
                            .desired_width(180.0),
                    );

                    ui.label("Texto:");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.new_value)
                            .hint_text("Pega o escribe aquí el contenido...")
                            .desired_rows(2)
                            .desired_width(ui.available_width() - 90.0),
                    );

                    if ui.button("Añadir").clicked() {
                        if self.new_key.trim().is_empty() {
                            self.set_err("La clave tEXt no puede estar vacía.");
                        } else {
                            self.entries.push(TextEntry {
                                key: self.new_key.clone(),
                                value: self.new_value.clone(),
                            });
                            self.new_key.clear();
                            self.new_value.clear();
                            self.set_ok("Entrada tEXt añadida (pulsa Guardar para escribir en disco).");
                        }
                    }
                });
            });

            ui.add_space(8.0);

            let mut remove_idx: Option<usize> = None;

            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.entries.is_empty() {
                    ui.label("Este PNG no contiene chunks tEXt.");
                }

                for (idx, entry) in self.entries.iter_mut().enumerate() {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{}", idx + 1));
                            ui.label("Clave:");
                            ui.add(
                                egui::TextEdit::singleline(&mut entry.key)
                                    .desired_width(200.0),
                            );

                            if ui.button("Copiar texto").clicked() {
                                ctx.copy_text(entry.value.clone());
                            }

                            if ui.button("Eliminar").clicked() {
                                remove_idx = Some(idx);
                            }
                        });

                        ui.add(
                            egui::TextEdit::multiline(&mut entry.value)
                                .desired_rows(4)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.add_space(6.0);
                }
            });

            if let Some(i) = remove_idx {
                self.entries.remove(i);
                self.set_ok("Entrada eliminada de la lista (pulsa Guardar para aplicar al archivo).");
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([860.0, 620.0])
            .with_title("Editor de chunks tEXt en PNG"),
        ..Default::default()
    };

    eframe::run_native(
        "Editor de chunks tEXt en PNG",
        options,
        Box::new(|_cc| Ok(Box::new(PngTextApp::default()))),
    )
}