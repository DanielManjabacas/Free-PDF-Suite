# Free PDF Suite

**English** · [Español](#español)

A free and open source PDF suite, written in Rust. It is made of two separate apps, so that reading stays light and fast:

- **Reader** (`free-pdf-reader`): opens, shows and searches PDFs.
- **Editor** (`free-pdf-editor`): merges and splits PDFs. Adding text, notes and hand-drawn or image signatures comes next.

Windows comes first. The apps are in Spanish for now.

## Reader

- Open files with the button, by dropping them on the window, or with "Open with" in Explorer.
- Open password-protected PDFs.
- See the chapters of the document and jump to any of them.
- See the page number at all times, and type another one to go there.
- Search for text, ignoring case and accents.
- Select text with the mouse and copy it. A double click selects a word.

| Key | Action |
| --- | --- |
| Ctrl O | Open a PDF |
| Ctrl F | Search |
| Ctrl G | Type a page number to go to |
| Ctrl B | Show or hide the chapters |
| Ctrl C | Copy the selected text |
| Ctrl A | Select all the text |
| Enter or F3 | Next match (with Shift, the previous one) |
| Ctrl +, Ctrl -, Ctrl wheel | Zoom |
| Ctrl 0 | Actual size |
| Page Up, Page Down, Home, End | Move through the document |

## Editor

- Add several PDFs and see all their pages together.
- Drag pages to reorder them. Turn them or leave them out.
- Save all the pages as one PDF, save only the selected ones, or save each page as its own PDF.
- Originals are never changed. Pages are copied as they are, without losing quality.

New files don't keep the bookmarks, the password or the validity of digital signatures of the originals.

| Key | Action |
| --- | --- |
| Ctrl O | Add PDFs |
| Click, Ctrl click, Shift click | Select one page, several, or a range |
| Ctrl A | Select all pages |
| Delete | Leave out the selected pages |
| Ctrl S | Save all the pages as one PDF |

## Download

The apps for each version will be published in [Releases](https://github.com/DanielManjabacas/Free-PDF-Suite/releases).

## Build

You need [Rust](https://rustup.rs).

```
cargo run --release --package reader
cargo run --release --package editor
cargo test --workspace
```

## Code

- `crates/engine`: opens, draws and searches PDFs. Only this crate knows the [hayro](https://github.com/LaurenzV/hayro) library, so that it can be replaced with our own code.
- `crates/assembler`: builds new PDFs out of pages of others. Only this crate knows the [lopdf](https://github.com/J-F-Liu/lopdf) library.
- `crates/viewer`: the document view of the reader, and the password prompt that both apps share.
- `apps/reader` and `apps/editor`: the apps.

To publish a version, push a tag such as `v0.1.0`. GitHub Actions then builds the apps and creates the release.

## License

[GPL-3.0](LICENSE)

---

# Español

[English](#free-pdf-suite) · **Español**

Suite de PDF gratuita y de código abierto, escrita en Rust. Son dos aplicaciones separadas, para que leer sea ligero y rápido:

- **Lector** (`free-pdf-reader`): abre, muestra y busca en los PDF.
- **Editor** (`free-pdf-editor`): une y separa PDF. Lo siguiente será añadir texto, notas y firmas dibujadas a mano o en imagen.

Primero para Windows. Por ahora, las aplicaciones están en español.

## Lector

- Abre archivos con el botón, arrastrándolos a la ventana o desde el Explorador con «Abrir con».
- Abre PDF protegidos con contraseña.
- Muestra el índice del documento y salta a cualquier capítulo.
- Muestra siempre el número de página; escribe otro para ir a ella.
- Busca texto sin distinguir mayúsculas ni acentos.
- Selecciona texto con el ratón y cópialo. Un doble clic selecciona una palabra.

| Tecla | Acción |
| --- | --- |
| Ctrl O | Abrir un PDF |
| Ctrl F | Buscar |
| Ctrl G | Escribir la página a la que ir |
| Ctrl B | Mostrar u ocultar el índice |
| Ctrl C | Copiar el texto seleccionado |
| Ctrl A | Seleccionar todo el texto |
| Intro o F3 | Resultado siguiente (con Mayús, el anterior) |
| Ctrl +, Ctrl -, Ctrl rueda | Zoom |
| Ctrl 0 | Tamaño real |
| Re Pág, Av Pág, Inicio, Fin | Moverse por el documento |

## Editor

- Añade varios PDF y ve todas sus páginas juntas.
- Arrastra las páginas para ordenarlas. Gíralas o quítalas.
- Guarda todas las páginas en un PDF, solo las seleccionadas, o cada página en su propio PDF.
- Los originales nunca se modifican. Las páginas se copian tal cual, sin perder calidad.

Los archivos nuevos no conservan los marcadores, la contraseña ni la validez de las firmas digitales de los originales.

| Tecla | Acción |
| --- | --- |
| Ctrl O | Añadir PDF |
| Clic, Ctrl clic, Mayús clic | Seleccionar una página, varias o un rango |
| Ctrl A | Seleccionar todas las páginas |
| Supr | Quitar las páginas seleccionadas |
| Ctrl S | Guardar todas las páginas en un PDF |

## Descargar

Las aplicaciones de cada versión se publicarán en [Releases](https://github.com/DanielManjabacas/Free-PDF-Suite/releases).

## Compilar

Necesitas [Rust](https://rustup.rs).

```
cargo run --release --package reader
cargo run --release --package editor
cargo test --workspace
```

## Código

- `crates/engine`: abre, dibuja y busca en los PDF. Solo él conoce la librería [hayro](https://github.com/LaurenzV/hayro), para poder sustituirla por código propio.
- `crates/assembler`: crea PDF nuevos con páginas de otros. Solo él conoce la librería [lopdf](https://github.com/J-F-Liu/lopdf).
- `crates/viewer`: la vista de documento del lector y la petición de contraseña que comparten las dos aplicaciones.
- `apps/reader` y `apps/editor`: las aplicaciones.

Para publicar una versión, sube una etiqueta como `v0.1.0`. GitHub Actions compila las aplicaciones y crea la Release.

## Licencia

[GPL-3.0](LICENSE)
