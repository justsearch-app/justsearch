`entities.json` was retrieved on 2026-11-17 from the WHATWG HTML Living Standard:
https://html.spec.whatwg.org/entities.json . It contains all 2,231 named-reference
spellings, including the 106 legacy spellings without a semicolon. Character data
is preserved; JSON formatting came through the web retrieval tool (the shell has
no DNS access). The independent external check uses its own frozen table.

From the repository root, `python3 -I -B crates/office/data/generate_entities.py`
regenerates `src/web_named.rs`; run `cargo fmt --all` afterwards. The generated
sorted table supports bounded longest-prefix lookup without a runtime JSON parser.
