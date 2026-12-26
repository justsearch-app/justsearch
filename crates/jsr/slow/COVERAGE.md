# jsr slow checks

Both sample and full runs use the real release program, temporary source folders and
private indexes. Existing B2/B3/B4/B7/B9/P5 and race checks are mapped in
`../tests/migration.tsv`, a table for reading that no program uses.

`long_questions.py` uses synthetic documents: an 81-document
initial fixture (including empty text), 16 questions, assertions that the fixture
tells the rules apart, history changes, and comparisons with an independent selection/BM25
oracle. Expected answers come from `jsr dump` and `jsr tokens`, never
product ranking or selection helpers. Paths must match exactly and scores differ
by less than 1e-9. Repetition changes selection, not the score. Each case runs in
both sample and full mode, with no reduced sizes or trial counts.

| Check | Cases and comparisons |
|---|---|
| W10, short-question oracle (W12) | `31`, `32`, `33`: boundary behavior, with every answer checked against independent exhaustive BM25. |
| W10 frequency and order | `late-repeated`, `equal-weight-order`, `name-only-last`, `log-not-reciprocal`: assert the fixture selects the discriminating words and distinguishes logarithmic rarity from reciprocal df. |
| W10 phrases | `several-phrases`, `over32-quoted`, `quote-order-overrides-earlier-mention`, `unclosed`, `quoted-late-repeat`, `closed-then-unclosed`: quote priority/order, phrase truncation and closed/unclosed quotes. |
| W10 candidate cap and absence | `256th`, `257th`, `absent-tail`: heavily repeated boundary words; assert inclusion/exclusion at the cap; absent body words follow present ones. |
| W11 rewritten history | Remove 35 documents, replace 25; compare all 16 answers with a fresh final index (ignore only time and commit), and with the live oracle. Assert history changes word selection and counting stale documents would change it again. |
| W14 observable cap | Compare hits for the first 256 distinct words and the same prefix plus repeated 257th and later quoted words. Lookup count remains unverified: the CLI exposes no lookup counter. |
| W11 unmerged history | 100 documents, remove 10, `--commit-every 1000 --piece-merge-bytes 1`; 31 quoted anchors plus red/blue. Assert live selection ends in red, stale selection in blue; historical and fresh answers agree except time/commit, and both agree with independent live BM25. The mostly-live old piece remains rather than being rewritten before search. |

First-form word-piece refusal is checked through the real CLI by
`first_form_word_pieces_are_refused_unchanged_by_every_opener` in `../tests/cli.rs`,
using the stored `../tests/first-form-index` fixture made by an earlier version (662bf26), which now
carries the current engine-row marker (its stored rows keep the old encoding), so the
row-form check does not compete and the word-piece refusal is what every opener must report. Every opener
(search, list, dump, check, index, drop and forget) must refuse it as another form and
leave every file unchanged. The test catches both
the writer's and the reader's unchecked-form planted faults.

To compare the ranking on a folder of your own, see measure C in
[Building and checks](../../../docs/building-and-checks.md#measures-of-the-slow-check).
