# Third-party material

tma-office is MIT ([LICENSE](LICENSE)). The pages also hold work by others, under its own licence.

| What                                                                        | Licence                            | Where its notice is                                                                                 |
| --------------------------------------------------------------------------- | ---------------------------------- | --------------------------------------------------------------------------------------------------- |
| [WordCraft](https://github.com/storytold/wordcraft): the editor and drawing | MIT OR Apache-2.0                  | Its `NOTICE` and `ATTRIBUTION.md`; also in the editor under File > Account > About                  |
| [craft-libs](https://github.com/storytold/craft-libs): what it is built on  | MIT OR Apache-2.0                  | Its `NOTICE` and `ATTRIBUTION.md`                                                                   |
| Fonts inside the editor: Source Sans, Source Serif, Inter, JetBrains Mono   | SIL Open Font License 1.1          | WordCraft's `assets/fonts/`                                                                         |
| Noto fonts, fetched when a document needs one                               | SIL Open Font License 1.1          | `/office/fonts/<name>.LICENSE.txt`, beside each font                                                |
| English word lists (SCOWL, Moby) from craft-i18n                            | SCOWL's own; public domain         | `LICENCE-SCOWL.txt` in [craft-i18n](https://github.com/storytold/craft-i18n), and inside the editor |
| Dictionaries for other languages, fetched when a document needs one         | Differs, see the notice file       | `/office/dictionaries/<language>.LICENSE.txt`, beside each dictionary                               |
| French, Dutch and European Portuguese dictionaries, inside the editor       | MPL 2.0; BSD or CC BY 3.0; MPL 1.1 | In the editor under File > Account > About, and in the dictionaries' source below                   |
| Rust crates                                                                 | See `deny.toml`                    | Each crate; `cargo deny check licenses` lists them                                                  |

The dictionaries come unchanged from [wooorm/dictionaries](https://github.com/wooorm/dictionaries) and the fonts
unchanged from [google/fonts](https://github.com/google/fonts), each at the commit in `xtask/downloads.tsv`. Spanish,
Portuguese and Polish are offered under several licences; the MPL is the one used here. Croatian is LGPL 2.1 or SISSL.

The ArtCraft and WordCraft names and logos belong to the ArtCraft Team. TMA Office is not made or endorsed by them.
