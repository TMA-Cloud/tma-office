# TMA Office

View and edit Word, Excel, PowerPoint and PDF files in the browser, for [TMA Cloud](https://github.com/TMA-Cloud/TMA).
Written in Rust and compiled to WebAssembly: a document is opened, drawn and changed in the browser, and goes nowhere but
to your own TMA Cloud.

TMA Cloud's `docker-compose.yml` starts it by itself. There is nothing to set up: no setting, key, database or volume,
and no port to open. TMA Cloud passes `/office/` on to it.

The editors are [WordCraft](https://github.com/storytold/wordcraft), [GridCraft](https://github.com/storytold/gridcraft),
[DeckCraft](https://github.com/storytold/deckcraft) and [PdfCraft](https://github.com/storytold/pdfcraft) by the ArtCraft
team, each used as a library at one fixed commit; see [THIRD-PARTY.md](THIRD-PARTY.md).

| Page                              | Edits                  | Shows only                      |
| --------------------------------- | ---------------------- | ------------------------------- |
| `/office/word/edit/`, `.../view/` | docx, docm, dotx, dotm | doc, dot                        |
| `/office/excel/`                  | xlsx, xlsm, xltx, xltm | xls, xlt, xlsb, ods, csv, tsv   |
| `/office/powerpoint/`             | pptx, potx, ppsx       | ppt, pps, pot, pptm, potm, ppsm |
| `/office/pdf/`                    | pdf                    |                                 |

A file that an edit would harm is shown only too, and the page says why. Of an ods file only the values are shown: a copy
saved from it has the results of its formulas, not the formulas.

| Folder               | What it is                                                                                       |
| -------------------- | ------------------------------------------------------------------------------------------------ |
| `editors/word`       | The editor page, the view-only page, and Word's spelling and fonts                               |
| `editors/excel`      | The page for workbooks                                                                           |
| `editors/powerpoint` | The page for presentations                                                                       |
| `editors/pdf`        | The page for PDFs, and the worker that reads scanned pages (OCR)                                 |
| `editors/*/check`    | Saves a document once in memory before editing; what would be lost makes it view-only            |
| `editors/shell`      | Around every editor: saving, AutoSave, view-only, names and fonts                                |
| `editors/shared`     | Source files that each editor compiles as its own                                                |
| `apps/server`        | `tma-office`, the server that hands out the pages on port 3200                                   |
| `crates/tma-host`    | Shared by all pages: TMA Cloud's file API, the edit lock, notices, colours                       |
| `crates/office-*`    | Which fonts a document needs, and what is inside a docx, xlsx or pptx                            |
| `tests/browser`      | Tries the built pages in Chromium, Firefox, WebKit and as a phone, with a stand-in for TMA Cloud |
| `xtask`              | `cargo xtask`: checks, downloads and page builds                                                 |

## Build from source

You need Rust, [trunk](https://trunkrs.dev) 0.22.1, curl and Node.js (for Prettier).

```bash
rustup target add wasm32-unknown-unknown
cargo xtask pages                 # build the pages into dist/; `pages pdf` builds one
cargo run --release -p tma-office # serve them on http://127.0.0.1:3200/office/
```

The pages need TMA Cloud in front of them. In a checkout of TMA Cloud, `cargo xtask demo` starts one on
<http://127.0.0.1:3100> that finds this server by itself.

`docker build -t tma-office .` builds the image. It takes a while: the released pages are optimized as a whole. With the
pages already in `dist/` from `cargo xtask pages --release`, `docker build --build-context pages=dist -t tma-office .`
takes minutes.

## License

[MIT](LICENSE)
