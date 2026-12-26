# Cases of the scans stage held by this part's tests

The case list comes from a larger suite that runs the real CLI, store, drawing helper and models.
That suite is not in this repository. The cases that need no real model are tests of this part
(`src/tests.rs`), against the in-memory ledger, scripted drawer and scripted runner: the stage's
own decisions and order. The last column names what these tests leave open: the CLI, the store,
the engine's rows and reports, real files or real decoding. Tests of `jsr` and `engine` cover
some of it.

Sizes: a page is 8×8 grey pixels of one byte, its recognised text `word<byte>` (no lines for a
white page).

| Case | Held here by | Sizes and comparisons here | Not covered here |
|---|---|---|---|
| P6-1 interface `--models`, `--runtime`, `--runner`, `--recognize-threads`, `--bound` | — | — | CLI options (all of it) |
| P6-1 formats-composition-utf8-marks | `composition_preserves_equal_offsets_utf8_tail_and_fields`, `a_page_is_drawn_recognised_composed_and_served` | marks in order and at UTF-8 boundaries (`é 雪`), fields kept, equal page offsets, the text after the pages moved to its byte offset; one composition per file | real formats and decoders, `check` |
| P6-1 blank-completes-once | `a_blank_page_is_kept_no_text_and_never_tried_again` | 1 blank page: one `recognized` record `no-text`, composition `no-text`; second run: no recognition, kept records, rows and served record equal | "committed" not printed (engine) |
| P6-1 chars-cut-and-raised | `chars_cut_then_raised_composes_again_without_recognising` | chars=31: composition `cut chars`, 31 characters; chars=10000: recognitions equal (1), drawings equal byte for byte, composition `full` | — |
| P6-1 equal-offset-pages-after-pages | `composition_preserves_equal_offsets_utf8_tail_and_fields` | 2 pages at offset 0, `after-pages` at 5 → 19, notes and `field-author` kept | seeding through storetool |
| P6-1 reader-removed-page-mark | `composition_chars_cut_wins_and_missing_marks_are_named` | page 2's mark absent: its text not placed, `cut chars`, page named in notes | seeding through storetool |
| P6-1 real-recognition | — | — | real model (all of it) |
| P6-2 reading-first-portions-complete-file | `no_provisional_answer_crosses_a_portion_commit`, `a_portion_ends_after_sixteen_page_decisions` | 18 pages: the first commit holds 16 drawn and 16 recognised records and serves no composition, before page 17 is drawn; complete composition served after page 18 | reader commit before recognition, search during the run |
| P6-2 physical-waiting-coverage | `without_models_the_last_complete_composition_keeps_serving` (waiting count and reason per place) | waiting 1, reason `models/runtime not supplied` | 6 pages over two places, report/list/search fields |
| P6-3 unchanged-forced-move-copy | `a_page_is_drawn_recognised_composed_and_served` (unchanged), `a_copy_of_a_recognised_file_recognises_nothing` | unchanged: no drawing, no recognition, kept records equal; another place of the same 3-page content: no opening, drawing or runner, same served composition, kept records equal | forced fingerprinting, moves, hits |
| P6-3 duplicate-pixels-and-content-ownership | `the_same_pixels_on_two_pages_are_recognised_once`, `repeated_pages_make_one_attempt_a_run` | same pixels on pages 1–2 (and 1–3): one recognition, 3 drawn records; drained before reuse | two places; distinct content with the same pixels |
| P6-3 pixel-ceiling-raise-lower | `a_pixel_ceiling_raised_draws_again_and_lowered_keeps_the_full_result` | pixels=10: no recognition, 1 drawn `over pixels`, composition `cut pixels`; pixels=50000000: 1 recognition; pixels=10 again: still 1, full text serves | — |
| P6-3 bound-matrix (full, no-text, died, over pixels × file-bytes, memory-bytes, pixels, chars) | `raised_bounds_keep_serving_results_and_draw_over_pixels_again` | the 16 combinations with the values (pixels 10→11 or 100000→200000, file-bytes +1, memory-bytes +1, chars +1; died made by two runs): recognitions equal; `drawn`/`recognized` records equal byte for byte, except over pixels under a raised drawing bound: drawn again (2 drawn records) | — |
| P6-3 variant-model, -setting, -pdf, -drawing | `without_models_raised_chars_recomposes_the_last_served_model`, `without_models_the_last_complete_composition_keeps_serving` (served model kept, no mixed models) | two model makers; the served model's composition kept | checks-only builds, gated replacement during a run |
| P6-4 death-timeout-death | `death_timeout_death_keeps_died_at_the_second_death` | die, hang, die: nothing kept after the time-out, one `recognized` `died` after the third run | — |
| P6-4 three-timeouts-stop | `three_timeouts_stop_until_a_reset` | 4 runs: 3 recognitions, no record, reason `recognition time-out limit`; changed request (ms) tries again | report text |
| P6-4 duplicate-page-copy-attempt-identity | `repeated_pages_make_one_attempt_a_run` | 3 same pages, die: run 1 one recognition and no record; run 2 two recognitions in all, one `died` | the copy (two places) |
| P6-4 fivehundred-pages-progress | — | — | the per-page helper time bound (timing) |
| P6-4 real-runner-parent-death-and-resume | — | — | real runner, parent kill |
| P6-4 runner-die (and the other wire modes) | `two_deaths_keep_died`, `an_answer_is_kept_only_once_the_next_exchange_or_the_closing_confirms_it` | first death not kept, second kept `died` and serving after; a rejected answer counts one death against its own pixels | the wire faults (malformed, wrong number, extra, huge, closed input, blocked output) are the runner owner's: `runner::tests`, `slow/` |
| P6-5 kept-without-models | `without_models_the_last_complete_composition_keeps_serving` | no opening, no runner, served composition kept | dump, check, list |
| P6-5 unavailable-models, -runtime, -not-library, -runner, -startup, -model-hash, -dictionary-hash | `an_unavailable_runner_leaves_pages_waiting_with_its_reason` | no runner: page waiting with the runner's reason, nothing drawn or kept, file not opened; next run with a runner serves | each cause's diagnosis (`scan_model::command`), ordinary text indexed |
| P6-6 second-opening-same-stat, -remove, -link | `a_changed_file_at_the_second_opening_waits_for_its_reader` | gone/link, changed before, changed during: place waits once, nothing drawn or served, reason named; after the reader's next reading, served | the engine's checks on the real file (`run::ledger`) |
| P6-7 references-drop-forget-held, empty-and-missing-root | — | — | engine (all of it) |
| P6-8 unfinished-present, unfinished-absent | `a_resumed_file_recognises_only_its_missing_pages` | 18 pages, 16 kept: the next run recognises pages 17 and 18 only; not served before | file absent |
| P6-10 malformed-* | `page_record_unknown_parts_remain_opaque` | unknown parts stay opaque | record validation, `check` |
| P6-10 missing-linked-recognized, missing-linked-drawn | `check_composes_again_and_requires_each_page_line_drawn` | a removed `recognized`, `drawn` or reader record, changed text, or a drawn record of another outcome than its page line fails `check` (composed again from its sources); the rules R4 and the reading of notes are gone (part L) | `check`'s exit code |
| P6-10 unknown-kind-preserved, N4/N6 | — | — | engine (all of it) |
