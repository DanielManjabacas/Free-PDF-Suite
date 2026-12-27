![Free PDF Suite](assets/banner.png)

# Free PDF Suite

**English** · [Español](#español)

A free and open source PDF suite, written in Rust. It is made of two separate apps, so that reading stays light and fast:

- **Reader** (`free-pdf-reader`): opens, shows, searches and prints PDFs.
- **Editor** (`free-pdf-editor`): merges and splits PDFs, starts new ones from blank pages, fills in forms, and puts text, notes, highlights, drawings, signatures and watermarks on them.

Windows comes first. Both apps have the usual menus at the top, which show the keys of each option, and use the language of Windows: see [Languages](#languages).

## Reader

- Open files from the File menu, by dropping them on the window, or with "Open with" in Explorer.
- Open password-protected PDFs.
- See the chapters of the document and jump to any of them.
- See the page number at all times, and type another one to go there.
- Search for text, ignoring case and accents.
- Select text with the mouse and copy it. A double click selects a word.
- Read the notes that others left: rest the pointer on one, or on a highlighted text with a comment, to see who wrote it and what it says.
- Open the document in the editor with one click, to change it.
- Print all pages or some of them, on any printer of Windows.

| Key | Action |
| --- | --- |
| Ctrl O | Open a PDF |
| Ctrl P | Print |
| Ctrl E | Edit this document |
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

- **Open PDF** starts a new document from a PDF. **Attach PDF** adds another PDF to the ones you can take pages from, without closing anything.
- The source documents are on the left and the final document is on the right. Add all the pages of a source, or drag single ones to their place.
- See the final document as thumbnails, or from top to bottom as in the reader, with zoom, a page counter and a side bar to move through it.
- Drag pages to reorder them. Turn them or leave them out.
- Insert blank pages, also to make a document without any PDF. They are as big as the page before them, or A4.
- Add text, notes, images and drawings on top of the pages. Click one to move it, change its size or color, or remove it. In a project they stay editable.
- Highlight text in several colors. Where there is no text, as in scanned pages, any area can be highlighted.
- Fill in forms: texts, check boxes, options and lists. The new PDF still has the form, so it can be changed later. Calculations and other scripts of forms don't run.
- Sign by hand, or with an image of your signature, whose white background can be removed. This is a picture of a signature, not a digital signature with a certificate.
- Put a watermark, which can be a text or an image, on all pages or on the selected ones.
- Undo and redo any change to the final document.
- Save your work as a project (`.fpdfproj`) and go on editing another day. A project has its own copy of the PDFs, so you can move it or send it alone. PDFs with a password stay protected inside it.
- Export the final document as one PDF, export only the selected pages, or make a PDF of each page.
- Export a smaller PDF, in one of three qualities: photos and scans get less detail, and text stays the same.
- Print the final document, without having to export it first.
- Originals are never changed. Pages are copied as they are, without losing quality.

Printed pages keep their real size, or are made smaller to fit on the paper. Wide pages are turned to fill it.

New files don't keep the bookmarks, the password or the validity of digital signatures of the originals.

| Key | Action |
| --- | --- |
| Ctrl N | Start an empty project |
| Ctrl O | Open a PDF |
| Ctrl D | Attach PDFs |
| Ctrl S | Save the project |
| Ctrl E | Export the final document as a PDF |
| Ctrl P | Print the final document |
| Ctrl Z, Ctrl Y | Undo, redo |
| Ctrl G | Type a page number to go to, in the document view |
| Ctrl +, Ctrl -, Ctrl 0, Ctrl wheel | Zoom, in the document view |
| Click, Ctrl click, Shift click | Select one page, several, or a range |
| Ctrl A | Select all pages |
| Delete | Remove the selected text, note, image or drawing, or leave out the selected pages |
| Esc | Put the current tool away |

## Languages

The apps come in the 24 official languages of the European Union, and start in the first of the languages of Windows that they have, or in English. The Language menu changes it at any time, for both apps. The translations were made with AI, so corrections are welcome.

A language pack adds a language or changes texts, without building anything:

1. Choose **Language > Create a language pack** to save the texts of the current language to a file. You can also start from [one of these](crates/language/languages).
2. Open the file with Notepad and translate the text after each `=`. Lines that you leave out stay as they were.
3. Name it with the code of your language, such as `ca.lang` or `pt-BR.lang`, and choose **Language > Add a language pack**.

The apps keep a copy of the pack in `%APPDATA%\Free PDF Suite\languages`. To remove it, delete it there. Packs also work in a folder called `languages` next to the apps.

The font of the apps has Latin, Greek and Cyrillic letters, so languages with other scripts can't be shown yet.

## Download

Each version is in [Releases](https://github.com/DanielManjabacas/Free-PDF-Suite/releases):

- `free-pdf-suite-setup.exe` installs both apps, without the need of an administrator, with their shortcuts and an uninstaller. It is for Windows 10 and 11.
- `free-pdf-reader.exe` and `free-pdf-editor.exe` are the apps alone, which work without installing anything.

They are not signed yet, so Windows can show a warning the first time.

With the apps installed, and one of them as the default one, the Explorer shows the first page of each PDF instead of an icon. PDFs with a password keep the icon.

### Updates

From version 0.8.0 on, the installed apps keep themselves up to date. Once a day they ask GitHub for the list of versions, download the installer of a newer one in the background and check that it is the published file. It is installed when you close the reader and the editor, so it never interrupts your work. GitHub gets nothing about you or your files, other than the request itself.

**Help > Update automatically** turns it off, and **Help > Check for updates** looks for a new version at any time. The apps alone don't update themselves: that option tells you if there is a new version to download.

To open PDFs with the reader by default, choose **File > Use as the default PDF reader**, or leave that option on at the end of the installer. The settings of Windows then open, because only you can confirm it there.

## Code signing policy

The releases are not signed yet. We are applying to [SignPath Foundation](https://signpath.org), which signs open source projects. If it accepts this one, these will be the terms: free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Only what GitHub Actions builds from the code of this repository is signed.
- Committer, reviewer and approver of each signature: [DanielManjabacas](https://github.com/DanielManjabacas).

### Privacy

The apps don't collect data, and your PDFs never leave your computer. The apps connect only to GitHub, to look for new versions and download them: the installed ones once a day, as [Updates](#updates) explains, and the apps alone only when you ask. **Help > Update automatically** turns it off. [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) covers those connections.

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
- `crates/language`: the texts of the apps in every language.
- `crates/printing`: prints PDFs on the printers of Windows.
- `crates/thumbnails`: shows the first page of PDFs in the Explorer of Windows.
- `crates/updates`: finds, downloads and installs new versions.
- `crates/viewer`: the document view of the reader, and the menus, controls and password prompt that both apps share.
- `apps/reader` and `apps/editor`: the apps.
- `assets`: the logo and the icons of the apps.
- `installer`: the script of the installer, for [Inno Setup](https://jrsoftware.org/isinfo.php).

To publish a version, push a tag such as `v0.1.0`. GitHub Actions then builds the apps and the installer, and creates the release.

## License

[GPL-3.0](LICENSE). The font, [IBM Plex Sans](https://github.com/IBM/plex), has the [SIL Open Font License](crates/viewer/fonts/LICENSE-IBMPlexSans.txt), and the icons of the buttons, from [Lucide](https://lucide.dev), the [ISC and MIT licenses](crates/viewer/fonts/LICENSE-Lucide.txt). The text that is added to pages uses [Liberation Sans](https://github.com/liberationfonts/liberation-fonts), also with the [SIL Open Font License](crates/assembler/fonts/LICENSE).

---

# Español

[English](#free-pdf-suite) · **Español**

Suite de PDF gratuita y de código abierto, escrita en Rust. Son dos aplicaciones separadas, para que leer sea ligero y rápido:

- **Lector** (`free-pdf-reader`): abre, muestra e imprime los PDF, y busca en ellos.
- **Editor** (`free-pdf-editor`): une y separa PDF, empieza otros nuevos con páginas en blanco, rellena formularios y les pone texto, notas, resaltados, dibujos, firmas y marcas de agua.

Primero para Windows. Las dos aplicaciones tienen arriba los menús de siempre, que muestran las teclas de cada opción, y usan el idioma de Windows: mira [Idiomas](#idiomas).

## Lector

- Abre archivos desde el menú Archivo, arrastrándolos a la ventana o desde el Explorador con «Abrir con».
- Abre PDF protegidos con contraseña.
- Muestra el índice del documento y salta a cualquier capítulo.
- Muestra siempre el número de página; escribe otro para ir a ella.
- Busca texto sin distinguir mayúsculas ni acentos.
- Selecciona texto con el ratón y cópialo. Un doble clic selecciona una palabra.
- Lee las notas que dejaron otros: deja el puntero sobre una, o sobre un texto resaltado con comentario, para ver quién la escribió y qué dice.
- Abre el documento en el editor con un clic, para cambiarlo.
- Imprime todas las páginas o algunas, en cualquier impresora de Windows.

| Tecla | Acción |
| --- | --- |
| Ctrl O | Abrir un PDF |
| Ctrl P | Imprimir |
| Ctrl E | Editar este documento |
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

- **Abrir PDF** empieza un documento nuevo a partir de un PDF. **Adjuntar PDF** añade otro PDF del que sacar páginas, sin cerrar nada.
- A la izquierda están los documentos de origen y a la derecha el documento final. Añade todas las páginas de un origen o arrastra solo algunas a su sitio.
- Mira el documento final en mosaico, o de arriba abajo como en el lector, con zoom, contador de páginas y una barra lateral para moverte por él.
- Arrastra las páginas para ordenarlas. Gíralas o quítalas.
- Inserta páginas en blanco, también para hacer un documento sin partir de ningún PDF. Tienen el tamaño de la página anterior, o A4.
- Añade texto, notas, imágenes y dibujos encima de las páginas. Haz clic en uno para moverlo, cambiar su tamaño o su color, o quitarlo. En un proyecto siguen siendo editables.
- Resalta texto en varios colores. Donde no hay texto, como en las páginas escaneadas, se puede resaltar cualquier zona.
- Rellena formularios: textos, casillas, opciones y listas. El PDF nuevo conserva el formulario, así que se puede cambiar después. Los cálculos y otros programas de los formularios no se ejecutan.
- Firma a mano o con una imagen de tu firma, a la que se le puede quitar el fondo blanco. Es el dibujo de una firma, no una firma digital con certificado.
- Pon una marca de agua, de texto o de imagen, en todas las páginas o en las seleccionadas.
- Deshaz y rehaz cualquier cambio del documento final.
- Guarda el trabajo como proyecto (`.fpdfproj`) y sigue editando otro día. El proyecto lleva su propia copia de los PDF, así que puedes moverlo o enviarlo solo. Los PDF con contraseña siguen protegidos dentro.
- Exporta el documento final a un PDF, solo las páginas seleccionadas, o un PDF por página.
- Exporta un PDF que ocupe menos, en una de tres calidades: las fotos y los escaneos pierden detalle, y el texto queda igual.
- Imprime el documento final, sin tener que exportarlo antes.
- Los originales nunca se modifican. Las páginas se copian tal cual, sin perder calidad.

Las páginas se imprimen a su tamaño real, o más pequeñas si no caben en el papel. Las apaisadas se giran para llenarlo.

Los archivos nuevos no conservan los marcadores, la contraseña ni la validez de las firmas digitales de los originales.

| Tecla | Acción |
| --- | --- |
| Ctrl N | Empezar un proyecto vacío |
| Ctrl O | Abrir un PDF |
| Ctrl D | Adjuntar PDF |
| Ctrl S | Guardar el proyecto |
| Ctrl E | Exportar el documento final a PDF |
| Ctrl P | Imprimir el documento final |
| Ctrl Z, Ctrl Y | Deshacer, rehacer |
| Ctrl G | Escribir la página a la que ir, en la vista de documento |
| Ctrl +, Ctrl -, Ctrl 0, Ctrl rueda | Zoom, en la vista de documento |
| Clic, Ctrl clic, Mayús clic | Seleccionar una página, varias o un rango |
| Ctrl A | Seleccionar todas las páginas |
| Supr | Quitar el texto, la nota, la imagen o el dibujo seleccionado, o las páginas seleccionadas |
| Esc | Dejar la herramienta actual |

## Idiomas

Las aplicaciones vienen en los 24 idiomas oficiales de la Unión Europea y empiezan en el primero de los idiomas de Windows que tengan, o en inglés. El menú Idioma lo cambia cuando quieras, para las dos aplicaciones. Las traducciones se hicieron con IA, así que las correcciones son bienvenidas.

Un paquete de idioma añade un idioma o cambia textos, sin compilar nada:

1. Elige **Idioma > Crear paquete de idioma** para guardar en un archivo los textos del idioma actual. También puedes partir de [uno de estos](crates/language/languages).
2. Abre el archivo con el Bloc de notas y traduce el texto que va después de cada `=`. Las líneas que quites se quedan como estaban.
3. Ponle como nombre el código de tu idioma, como `ca.lang` o `pt-BR.lang`, y elige **Idioma > Añadir paquete de idioma**.

Las aplicaciones guardan una copia del paquete en `%APPDATA%\Free PDF Suite\languages`. Para quitarlo, bórralo de ahí. Los paquetes también funcionan en una carpeta llamada `languages` junto a las aplicaciones.

El tipo de letra tiene letras latinas, griegas y cirílicas, así que todavía no se pueden mostrar idiomas con otras escrituras.

## Descargar

Cada versión está en [Releases](https://github.com/DanielManjabacas/Free-PDF-Suite/releases):

- `free-pdf-suite-setup.exe` instala las dos aplicaciones, sin necesidad de ser administrador, con sus accesos directos y un desinstalador. Es para Windows 10 y 11.
- `free-pdf-reader.exe` y `free-pdf-editor.exe` son las aplicaciones sueltas, que funcionan sin instalar nada.

Todavía no están firmadas, así que Windows puede mostrar un aviso la primera vez.

Con las aplicaciones instaladas, y una de ellas como predeterminada, el Explorador muestra la primera página de cada PDF en lugar de un icono. Los PDF con contraseña siguen con el icono.

### Actualizaciones

Desde la versión 0.8.0, las aplicaciones instaladas se mantienen al día solas. Una vez al día piden a GitHub la lista de versiones, descargan en segundo plano el instalador de la que sea más nueva y comprueban que es el archivo publicado. Se instala cuando cierras el lector y el editor, así que nunca interrumpe tu trabajo. GitHub no recibe nada sobre ti ni sobre tus archivos, aparte de la propia petición.

**Ayuda > Actualizar automáticamente** lo desactiva, y **Ayuda > Buscar actualizaciones** mira si hay una versión nueva cuando quieras. Las aplicaciones sueltas no se actualizan solas: esa opción te avisa si hay una versión nueva para descargar.

Para abrir los PDF con el lector de forma predeterminada, elige **Archivo > Usar como lector de PDF predeterminado**, o deja marcada esa opción al final del instalador. Se abre entonces la configuración de Windows, porque solo tú puedes confirmarlo ahí.

## Política de firma de código

Las versiones todavía no están firmadas. Vamos a solicitarlo a [SignPath Foundation](https://signpath.org), que firma proyectos de código abierto. Si acepta este, las condiciones serán estas: firma de código gratuita de [SignPath.io](https://signpath.io), con certificado de [SignPath Foundation](https://signpath.org).

- Solo se firma lo que GitHub Actions compila a partir del código de este repositorio.
- Quien sube los cambios, los revisa y aprueba cada firma: [DanielManjabacas](https://github.com/DanielManjabacas).

### Privacidad

Las aplicaciones no recogen datos y tus PDF nunca salen de tu ordenador. Las aplicaciones solo se conectan a GitHub, para buscar versiones nuevas y descargarlas: las instaladas una vez al día, como explica [Actualizaciones](#actualizaciones), y las sueltas solo cuando tú lo pides. **Ayuda > Actualizar automáticamente** lo desactiva. A esas conexiones se les aplica la [declaración de privacidad de GitHub](https://docs.github.com/es/site-policy/privacy-policies/github-general-privacy-statement).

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
- `crates/language`: los textos de las aplicaciones en cada idioma.
- `crates/printing`: imprime los PDF en las impresoras de Windows.
- `crates/thumbnails`: muestra la primera página de los PDF en el Explorador de Windows.
- `crates/updates`: busca, descarga e instala las versiones nuevas.
- `crates/viewer`: la vista de documento del lector, y los menús, los controles y la petición de contraseña que comparten las dos aplicaciones.
- `apps/reader` y `apps/editor`: las aplicaciones.
- `assets`: el logo y los iconos de las aplicaciones.
- `installer`: el guion del instalador, para [Inno Setup](https://jrsoftware.org/isinfo.php).

Para publicar una versión, sube una etiqueta como `v0.1.0`. GitHub Actions compila las aplicaciones y el instalador, y crea la Release.

## Licencia

[GPL-3.0](LICENSE). El tipo de letra, [IBM Plex Sans](https://github.com/IBM/plex), tiene la [SIL Open Font License](crates/viewer/fonts/LICENSE-IBMPlexSans.txt), y los iconos de los botones, de [Lucide](https://lucide.dev), las [licencias ISC y MIT](crates/viewer/fonts/LICENSE-Lucide.txt). El texto que se añade a las páginas usa [Liberation Sans](https://github.com/liberationfonts/liberation-fonts), también con la [SIL Open Font License](crates/assembler/fonts/LICENSE).
