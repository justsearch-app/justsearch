# meaning

The meaning stage takes served text record keys from a ledger. It cuts the validated `text`
part and reuses confirmed vectors by content and group hashes. Each place receives a complete
state when all groups are available. A bounded full run may publish the first confirmed groups
as a searchable prefix while work on the rest continues. It gives the ledger a code for each passage from the kept
vector record, whether just admitted or reused. The engine owns the code rows with the
served places in row form 6. Both search passes use one pinned ledger. The part depends on
`jsr-record` and uses its lasting `vectors` form 1.

## Ledger

A `Version` names the served record and its content fingerprint. Only the text body contributes
words. A known record without a body, or a body without words, gives an empty state. Cut
ranges are half-open UTF-8 byte offsets. The group key is the content fingerprint, kind
`vectors`, form 1, SHA-256 of concatenated ordered passage hashes as `given`, the B8 maker and
empty bounds. Each passage hash is SHA-256 of the space-joined input. `State` keeps the maker,
cut version, passage and over-limit counts, and ordered group `given` values including repeats.
`inspect` checks a current state against its served text and visits passages for dump and check.

The engine supplies the ordered traversal of waiting places and the summary for the current maker
and cut. A waiting place has a served version but lacks a complete state. A current prefix is
always nonempty, holds contiguous whole groups, and is still counted as waiting. It uses the
same maker and vector addresses with the high bit of the cut number set; older readers treat it
as parked rather than complete. The last group and complete state use the original cut and group
format. The ledger reads staged
records first and keeps the first record under each key. It updates each state's summary when it
stages a row and clears the old last-try reason when a state replaces it. A last try describes a
failure for this maker and cut. It stays with the served version and carries no attempt count.

The ledger accounts for staged record and row bytes, including associated engine writes, and
publishes atomically. The stage checks portion limits before making another group and after writing
a place's row. The row shares the portion holding the last new group when later groups are reused. It can resume after a record-only commit. If the state
row exceeds the store item bound, the ledger reports it before staging any part of that row.
The stage keeps confirmed records and writes a last-try reason. A no-runner stage can give states
from vector records already kept, for a copied or returning text. Callers skip the stage on ordinary runs with no usable
model. The stage's report carries committed coverage, waiting reasons, group hits and writes,
runner starts, attempted exchanges including confirmations, and the number of places left unreached.
A startup refusal preserves already staged work and adds a run-wide reason to the report.
Damage and ledger errors reach the caller.

## Runner exchange

`Start` supplies a runner and its first complete payload. The owner verifies B8's maker and effective
threads, then requires equal pre-load and post-load library hashes on the platform's admitted list.
The build's runtime admission check supplies those entries. Tests pass their own list. The engine
and command select the executable and model paths and check the model file pins.

`VectorRunner` implements `Transport` over [runner-transport](../runner-transport/README.md).
Its launcher returns the initial payload for the stage's admission decision. The
`vector_runner_owner` example exercises the same exchanges over real pipes. The
shared transport owns framed reads, write and read deadlines, detection of unsolicited
output and cleanup. Requests are little-endian `EMRQ` frames with increasing numbers starting at 1.
The owner validates reply kind, number, count, exact size, per-row width, token count, finiteness
and unit norm. It sends an empty numbered request after each group and each question. Only an
accepted empty answer confirms the data. A failed exchange discards the group's or question's
data and ends the runner. Output found on a subsequent exchange is a failure of that exchange.
Closing anomalies are reported and confirmed results stand. A surviving process prevents
subsequent starts. The caller owns batch question restart limits and word fallback.

## Search

The caller provides an optional allowed set of place identities and a limit. Questions must have
the B8 maker and 384 finite binary32 values with length within 1e-3 of 1. Search reads one vector
record at a time for each allowed place with a current state. Scores accumulate binary64 products
in component order. Each file yields its best passage, choosing the earliest equal score.
The best N files sort by descending score, native relative path bytes, native folder path bytes,
then passage start. Each native path and folder pair identifies one place. There is no score floor.
Search keeps the question and the best N candidates and recuts one hit's served text at a time to
recover its range. An absent record or a different winning passage hash is damage.

## Bounds

| Bound | Source |
|---|---|
| Cut 1, 200 words, 4,096 UTF-8 bytes per passage | The word count follows an earlier experiment. The byte cap bounds unbroken text. |
| 64 passages per stored record | A design guess based on 29 passages per file in real use and the cost of retrying a group. |
| 16 distinct passages per request | A design guess. |
| 1 to 8 threads | The workers of the model program, measured ([jsr-embed](../../programs/jsr-embed/README.md)). |
| 65,616-byte request, 24,717-byte vector reply, 65,536-byte failure reason, 65,537-byte readiness payload and 65,545-byte largest response payload | Fixed wire protocol. The readiness read bound also accommodates the largest startup failure. |
| 384 numbers, 512 model tokens, permitted pre-limit counts 2–4,099 | B8's width and token limit. The wire maximum follows from one token per UTF-8 byte, one initial space token and two boundary tokens. |
| Unit-length tolerance 1e-3 | The vector record rule. The tolerance is a design guess. |
| 8 MiB default portion bytes, 5,000 rows | The engine's limits, applied to both meaning records and rows. The ledger supplies the byte budget and may use a smaller row limit. |
| Two tries per group, 21 starts per stage, 60/30/5 seconds for readiness, exchange and closing | Design guesses. The transport enforces the deadlines. |

## Searched passage code

The code pass prepares the question once, walks byte-bounded pages of the current maker's
and cut's code rows, and takes the best eight groups of each place and the best 1,000
overall. Ties use relative path bytes, native folder bytes and group number. It validates
every estimated code and compares the unfiltered passage count with the summary. Each
selected vector record must match its row. Every passage in that record is scored with
the exact sum, and the hit verifies the cited passage against the served text. A
well-formed code change or damage in an unselected record can escape this pass. The
engine's `check` recomputes every group of codes. `jsr search --meaning --exact` scores all
eligible records. Requests above 100 files use that pass automatically.

The `code` module accepts a centre `c` of 384 binary64 values and a row-major 384 × 384 binary64
rotation `R`. Each passage or question vector contains 384 binary32 values. Vector and constant
components must be finite with magnitude at most 1,024. The passage code and the question side can
be made independently with the same constants.

Every addition, subtraction, multiplication, division and square root is a single IEEE 754
binary64 operation rounded to nearest, ties to even. Binary32 values convert exactly to binary64.
Sums start at positive zero and accumulate in increasing index order, with each product rounded
before the addition. The arithmetic uses separate multiplication and addition. Absolute value
clears the sign bit. Extrema start from the first element, replacing the least and greatest only
on strict `<` and `>` comparisons. `floor` is the mathematical floor of the rounded operand.

- For a passage `v`, compute `d_i = v_i − c_i`, `r = sqrt(Σ_i d_i · d_i)` and `u_i = d_i / r`, or
  positive zero when `r` is zero. Project `p_j = Σ_i u_i · R[i][j]` and set bit `j` exactly when
  `p_j > 0`. Compute `t = (Σ_j |p_j|) / sqrt(384)`, `a = r / t` (positive zero when `t` is zero),
  and `s = Σ_i v_i · c_i`. The 66-byte code holds 48 sign bytes (bit `j` at position `j mod 8` in
  byte `j / 8`, least significant bit first), followed by `s` and `a` as little-endian binary64
  and the number of set bits `count` as a little-endian 16-bit unsigned integer.
- For a question `q`, compute `e_i = q_i − c_i`, `qc = Σ_i c_i · e_i` and `g_j = Σ_i e_i · R[i][j]`.
  Let `low` and `high` be the least and greatest components of `g`, and `step = (high − low) / 15`.
  Each `k_j` is `floor((g_j − low) / step + 0.5)` clamped to 0–15, or zero when `step` is zero.
  The other coefficients are `alpha = (2 · low) / sqrt(384)`, `beta = (2 · step) / sqrt(384)` and
  `gamma = (Σ_j g_j) / sqrt(384)`.
- For an estimate, `w` is the integer sum of `k_j` over set passage bits. Convert `count` and `w`
  exactly to binary64 and compute `(s + qc) + a * ((alpha * count + beta * w) − gamma)` in the
  written order. A non-finite `s` or `a`, a count that disagrees with the sign bits, or a non-finite
  estimate reports damage.

The embedded B8 (`bekko-embedding-v1-a8m`) constants were made once for this
program. The centre is the mean of B8 vectors for 256 windows of the public legal
corpus. The rotation uses NumPy 2.3.5 `default_rng(20261115).standard_normal((384, 384))`,
followed by QR with columns signed by the diagonal of R. The shipped bytes are little-endian and a
test compares their SHA-256 to the pins in `src/code.rs`.

| Bundled file | SHA-256 |
| --- | --- |
| `constants/b8-centre.f64` | `8e2136f1ccd1b0ed952b58d952ff45915a843a96e061560a0bc53c257887cecb` |
| `constants/b8-rotation.f64` | `234764305b7970d05b4aa424e1ac755c372ce8b7157bf1b7901d20e89f9cdf3f` |

`codetool` is the line-oriented example for testing the module. Build it with
`cargo build --offline --release -p jsr-meaning --example codetool`. It uses the embedded constants
by default and accepts `--constants <centre file> <rotation file>` for overrides. Vector inputs are
3,072 hex digits encoding little-endian binary32 values. The example flushes every reply.

| Standard input | Reply |
| --- | --- |
| `code <vector>` | `code <132 hex digits>` |
| `question <vector>` | `question <64 hex digits for qc, alpha, beta, gamma as little-endian binary64> <384 hex digits for k_0 through k_383>` |
| `estimate <question vector> <code>` | `estimate <16 hex digits of binary64 bits, most significant first>` or `damage <reason>` |
| `time <n>` | `time <n> codes <nanoseconds>` for encoding a fixed vector `n` times |

Malformed or out-of-range input receives `refused <reason>`.

## Checks

Run `cargo test --offline -p jsr-meaning` and see [CASES.md](CASES.md) for plants.
