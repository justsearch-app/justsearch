# The stage's cases and the faults that fail them

Each case of part S's brief (D2) runs in `cargo test --offline -p jsr-scans` against the
in-memory ledger, scripted drawer and scripted runner of `src/tests.rs` (no store, no helper or
model process). The planted fault of each is a line of `tools/planted.sh`; `sh
tools/planted.sh` requires it to fail exactly that test.

| Case | Test (`src/tests.rs`) | Planted fault (line of tools/planted.sh) | What the fault does |
|---|---|---|---|
| C1 a page drawn and recognised and the file composed and served | `tests::a_page_is_drawn_recognised_composed_and_served` | `jsr-scans scan-compose-loses-lines tests::a_page_is_drawn_recognised_composed_and_served` | composition leaves out the recognised lines at the page marks (`decide::compose`) |
| C2 two deaths keep `died` | `tests::two_deaths_keep_died` | `jsr-scans scan-died-at-first-death tests::two_deaths_keep_died` | `decide::settle` keeps `died` at the first death |
| C3 three time-outs stop until a reset | `tests::three_timeouts_stop_until_a_reset` | `jsr-scans scan-attempts-conflated tests::three_timeouts_stop_until_a_reset` | `decide::settle` counts a time-out as a death |
| C4 the same pixels on two pages recognised once | `tests::the_same_pixels_on_two_pages_are_recognised_once` | `jsr-scans scan-reuse-not-drained tests::the_same_pixels_on_two_pages_are_recognised_once` | the waiting answer is not drained before its pixels are used again (`stage`, loop) |
| C5 an answer rejected by the next exchange counts a death against its own pixels and is not kept | `tests::an_answer_is_kept_only_once_the_next_exchange_or_the_closing_confirms_it` | `jsr-scans scan-answer-before-exchange-clean tests::an_answer_is_kept_only_once_the_next_exchange_or_the_closing_confirms_it` | an answer is kept when it arrives, before the next exchange or the closing confirms it |
| C6 no provisional answer is kept across a portion commit | `tests::no_provisional_answer_crosses_a_portion_commit` | `jsr-scans scan-portion-not-drained tests::no_provisional_answer_crosses_a_portion_commit` | the sixteenth decision's answer is not drained before the portion commit |
| C7 a portion ends after 16 page decisions | `tests::a_portion_ends_after_sixteen_page_decisions` | `jsr-scans scan-portion-of-seventeen tests::a_portion_ends_after_sixteen_page_decisions` | `File::flush` commits after 17 decisions |
| C8 models not supplied leaves the last composition serving | `tests::without_models_the_last_complete_composition_keeps_serving` | `jsr-scans scan-forgets-served-composition tests::without_models_the_last_complete_composition_keeps_serving` | without models the request ignores the place's served composition (`decide::request`) |

Mutations for D2 part d, one per case, as the faults above do (texts in `crates/scans/src`):

- C1 `decide.rs`: `if !plant("scan-compose-loses-lines") {` becomes `if false {`.
- C2 `decide.rs`: `keep: if a.deaths >= 2 ||` becomes `keep: if a.deaths >= 1 ||`.
- C3 `decide.rs`: `Outcome::Timeout if !plant("scan-attempts-conflated") => a.timeouts += 1,` becomes `Outcome::Timeout if false => a.timeouts += 1,`.
- C4 `stage.rs`: `}) && !plant("scan-reuse-not-drained")` becomes `}) && false`.
- C5 `stage.rs`: `if plant("scan-answer-before-exchange-clean") {` becomes `if true {`.
- C6 `stage.rs`: `|| self.session.portion + 1 >= PORTION && !plant("scan-portion-not-drained")` becomes `|| false`.
- C7 `stage.rs`: `let portion = if plant("scan-portion-of-seventeen") {` becomes `let portion = if true {`.
- C8 `decide.rs`: `if !explicit && !plant("scan-forgets-served-composition") {` becomes `if false {`.
