# Free PDF Suite

Suite de PDF gratuita y de código abierto, escrita en Rust. Son dos aplicaciones separadas:

- **Lector** (`free-pdf-reader`): solo para leer, para que sea ligero y arranque rápido.
- **Editor**: en preparación. Servirá para unir y separar PDF, y para añadir texto, notas y firmas dibujadas o en imagen.

## Lector

- Abre archivos con el botón, arrastrándolos a la ventana o desde el Explorador con «Abrir con».
- Abre PDF protegidos con contraseña.
- Busca texto sin distinguir mayúsculas ni acentos.

| Tecla | Acción |
| --- | --- |
| Ctrl O | Abrir un PDF |
| Ctrl F | Buscar |
| Intro o F3 | Resultado siguiente (con Mayús, el anterior) |
| Ctrl +, Ctrl -, Ctrl rueda | Zoom |
| Ctrl 0 | Tamaño real |
| Re Pág, Av Pág, Inicio, Fin | Moverse por el documento |

## Descargar

Los ejecutables de cada versión se publican en [Releases](https://github.com/DanielManjabacas/Free-PDF-Suite/releases).

## Compilar

Necesitas [Rust](https://rustup.rs).

```
cargo run --release --package reader
cargo test --workspace
```

## Código

- `crates/engine`: abre, dibuja y busca en los PDF. Es el único sitio que conoce la librería [hayro](https://github.com/LaurenzV/hayro), para poder sustituirla por código propio.
- `crates/viewer`: la vista de documento que comparten las aplicaciones.
- `apps/reader`: el lector.

Para publicar una versión, sube una etiqueta como `v0.1.0`; GitHub Actions compila los ejecutables y crea la Release.

## Licencia

[GPL-3.0](LICENSE)
