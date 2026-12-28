# Meaning stage cases

The stage tests exercise the public library with an in-memory ledger and a scripted peer speaking
the request and response payloads. The faults in the table are registered in `tools/planted.sh`.

| Design check | Local evidence | Planted faults |
|---|---|---|
| K1 cut | The Rust test checks the Python-only separators, offsets, joined hash, byte and word bounds. | `meaning-cut-python-space-omitted` |
| K4 inventory, K9 duplicates and native copies | Confirmed groups fill repeated positions, equal groups reuse one record, staged records serve copies, and zero-passage states count as served. The wire journal shows sorting and batching. Bit comparisons cover the unchanged binary32 data. | `meaning-inventory-omit-last-group`, `meaning-repeat-group-loses-positions`, `meaning-copy-sent-again`, `meaning-reference-vector-bits-changed` |
| Changed files | Only the new passages of a changed file reach the model; every vector is compared with its text. A record of before that is gone or damaged costs a request, a failing model is not taken for a working one, and nobody looks where nothing is missing. | `meaning-changed-file-asks-for-all`, `meaning-earlier-row-of-another-passage`, `meaning-earlier-passages-prove-the-model` |
| K5 exact ranking and M16 | Last group wins, negative scores qualify, equal passages use the first range, path and folder bytes break file ties, and the result is limited at N. A cancellation fixture distinguishes the order of binary64 addition. Direct library calls check allowed sets and question acceptance. | `meaning-scan-skip-last-group`, `meaning-ties-reverse-path`, `meaning-score-reversed-components`, `meaning-search-allowed-ignored`, `meaning-question-width-unchecked`, `meaning-question-finite-unchecked`, `meaning-question-norm-unchecked`, `meaning-question-unknown-maker-accepted`, `meaning-q-no-hits` |
| K7 current cut, K5 ranges | Search skips parked states. A valid record from different served text fails inspection and winning-passage hash validation. The named K7 variants exercise a raised cut with unchanged boundaries and one at 199 words. | `meaning-rank-parked`, `meaning-hit-hash-unchecked`, `meaning-check-groups-unchecked`. K7 variants are positive test builds. |
| K8 answer shape and group confirmation | A two-batch group receives a fault on its second data exchange or its confirmation. The retry starts at the first request and neither failed try persists any data. | `meaning-accept-bad-number`, `meaning-accept-bad-count`, `meaning-accept-bad-length`, `meaning-accept-bad-nan`, `meaning-accept-bad-inf`, `meaning-accept-bad-norm`, `meaning-accept-bad-token-low`, `meaning-accept-bad-token-high`, `meaning-accept-bad-partial`, `meaning-accept-bad-oversize`, `meaning-accept-bad-extra`, `meaning-unconfirmed-answer-kept`, `meaning-eof-confirms-answer`, `meaning-timeout-confirms-answer` |
| K8 retries, later output and survival | Recovery in the same run and on a later run, a healthy twenty-first start, a failed twenty-first start, confirmed question use despite subsequent failure, and refusal to start again after reported survival. | `meaning-retry-skipped`, `meaning-counts-cross-runs`, `meaning-start-budget-twenty`, `meaning-start-budget-twenty-two`, `meaning-late-output-revokes-previous`, `meaning-restart-after-surviving-runner` |
| K9 portions and resumption | Reopen after a ledger error following two record-only commits. State and last group appear together, row-only commits honor limits, oversized rows wait, and a no-work run does not walk places or read records. | `meaning-state-before-last-group`, `meaning-rows-not-counted`, `meaning-portion-bytes-ignored`, `meaning-row-bound-reason-lost`, `meaning-no-work-still-visits-rows` |
| K10 keys | Source hashes, maker, fingerprint, stored form and bounds are verified in separate runs with different portion sizes. | `meaning-key-changes-with-portion` |
| K11 kept records and K16 damage | Missing records leave a place waiting whose rows name them. Lookup verifies the address, inspection verifies references and group sources, and B8 rejects a valid form-1 vector of another width or an out-of-range count. | `meaning-carry-state-without-group`, `meaning-check-number-count-unchecked`, `meaning-check-missing-group-unchecked` |
| K12 readiness | Both library hashes, the list, maker, threads and framing are checked before any request. A startup refusal is reported and retains states served from kept records. | `meaning-search-ready-hash-before-fallback-lost`, `meaning-search-ready-hash-after-fallback-lost`, `meaning-startup-discards-reuse` |
| K17 text view | A vector record containing an extra part named `text` supplies no served text. | `meaning-vectors-as-text` |

The K8 tests here observe the transport
contract through the scripted peer. Process framing, blocked reads and writes, deadlines,
reaping and closing diagnostics on real processes are transport and integration checks. Store
publication, row serialization and accounting, pinning, import, CLI fallbacks and quality are
integration checks. The record part verifies lasting form constraints such as checksums, source
digests and finite values.

The group failure tests check that coverage and the committed row retain the latest exchange
reason after a second failure, after the last allowed start fails, and when the replacement
cannot start or is refused admission. Run their fault from the repository root with the same
runner used by `tools/planted.sh`.

```sh
python3 -I -B tools/checks.py plants <<'FAULTS'
jsr-meaning meaning-group-last-try-lost second_group_failure_keeps_the_second_exchange_reason
jsr-meaning meaning-group-last-try-lost exhausted_start_budget_keeps_the_last_exchange_reason
jsr-meaning meaning-group-last-try-lost replacement_launch_failure_keeps_the_exchange_reason
jsr-meaning meaning-group-last-try-lost replacement_admission_failure_keeps_the_exchange_reason
FAULTS
```
