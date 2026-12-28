# Store

The part `store` owns the index folder: it alone creates, renames and removes files there
([code rule 9](../../docs/code-rules.md)). It knows nothing about search and is checked alone, with meaningless content,
against a plain table kept in memory (design D6, R11).

## What it holds

One commit switches all three at once; a reader sees exactly one commit.

1. **The table**: byte keys to byte values, ordered by key (compared as bytes). Put, replace,
   delete; get; ordered ranges. This is where a caller keeps the list of files.
2. **Costly records** in the [lasting form](../record/README.md). Added and removed, never changed.
   The store reads only a record's outer form: length, key, checksum. It finds a record by its
   key, lists the keys that begin with a fingerprint, and copies records byte for byte.
3. **Pieces**: named byte strings written once (search structures). Added and dropped whole;
   read by position (`bytes at offset, length`). Names are 1–64 lowercase ASCII letters,
   digits or `-`; adding an already held or staged name is a usage error. Pieces can be taken
   in sequential portions through `add_piece_from_reader` (see the Rust interface below).

## Promises

- A commit is reported only after everything it names and the switch itself are flushed. A
  failed write or flush ends that writer's commit: it is not tried again, and that writer makes
  no further commit and performs no further disk operations. Before publication a failed write,
  flush or full disk leaves only the last reported commit visible; after publication recovery
  may also expose the complete new commit.
- After a stop at any moment, opening gives exactly the last reported commit, or the one that
  was in progress, complete. Files no commit names are removed by the next writer. A stop,
  a failed write, a failed flush or a full disk never leads to a damage report.
- Bytes that fail their checksum are never handed out: a changed byte or a cut in a committed
  file is reported as damage when those bytes are read. `check` reads everything.
- A record is never handed out under another key than its own. Adding the same key again keeps
  the first content. Removal removes it from every answer immediately at commit; its bytes
  can stay until upkeep rewrites the record file. Each live record is held byte for byte in
  exactly one record file named by the commit. After upkeep reports `more=0`, those record
  files hold exactly the live records.
- One writer per folder; a competing writer is refused as `locked`, including during the
  first creation when several writers saw an empty folder. Commits are numbered, and a
  commit's list is created so that creating it fails if it exists.
- Real-disk lock holds explicitly unlock when dropped, including on a failed opening. A
  writer's lock ends when it closes, and a commit's reader pins end with its last reader,
  even while a child being started retains a copy of the open file description on Linux.
- Any number of readers in any processes. Opening to read writes nothing: no file is created,
  changed or removed by a reader. A reader keeps its commit readable by a shared lock on that
  commit's lock file (the writer creates the file; the writer takes it alone before removing
  that commit's files). At each commit and upkeep, files that only older commits name are removed
  when their locks can be taken alone. Where the lock cannot be held, a reader whose commit's
  files are gone says "commit gone", never a mixture, and the caller reopens.
- The folder: accepted if it is empty, if it holds the marker, or if it holds nothing but the
  leftover of an interrupted first creation as the lasting form describes it (one regular file
  `justsearch-index.new` holding a beginning of the marker's content); otherwise refused,
  unchanged. An absent folder is refused; create an empty directory before opening.
  Reading an empty folder or interrupted first creation returns commit 0 without writing.
  A marker name that is not a regular file, or whose content does not begin as it must, is
  refused too; bytes after its required prefix are ignored. The store writes only into files
  it has just created, with creation that fails if the name exists, so nothing is written
  through a link. A file that exists is opened so that the opening itself fails on a link put
  in the name's place (Linux on x86-64 and ARM64, through the part `sys`): a name swapped for
  a link between a look and the opening gives a refusal or the index's own file, never the
  bytes of a file outside, and never a lock on one. On other systems there is only the look
  before the opening; that gap is open there. On every system this protects the names in
  the folder, not the path of the folder itself: a link in the place of the folder, or of a
  folder above it, is followed.
- The files the store creates are for their owner only (Unix: read and write for the owner,
  nothing for others, whatever the process's mask allows): the index holds the text of
  private files. The folder itself is made by the caller and keeps the permissions it was
  given; the store never creates it, and a folder that is not there is `refused`, for a
  writer as for a reader. On Windows a file takes the access list of its folder; nothing is set.
- An unknown store form is `AnotherForm` (`error form` in the example), distinct from damage,
  and leaves the folder unchanged.
- Every length read from the store's files is checked against the file and a bound before
  memory is taken for it.
- Shape of cost (design D11): opening does not read everything; a get or a short range reads a
  small part; a commit writes in proportion to what changed, plus the list of files; moving
  the table's files down its levels and rewriting record files after removals is **upkeep**,
  a call of its own, one bounded step per call, its work printed. See "The table in levels".
- Everything the store asks of the disk goes through one small interface, which also exists in
  memory and injects stops, failed writes, failed flushes and full disks. At a stop the memory
  disk independently keeps or loses every write since that file's last flush and every
  creation, link and removal of a name since the folder's last flush. Kept writes retain
  their original offsets: lost writes before a kept write leave zero bytes, and lost trailing
  writes shorten the file. It numbers every state a power loss can leave (`crash_states`,
  `crash_state`): each unsaved name change kept or lost, each unsaved write lost, kept whole
  or kept up to its middle, so 2^names × 3^writes states. The older seeded form (`crash`:
  seeds 0–3 for all lost, all kept, names only, content only; others mixtures, even ones with
  cut writes) is not used by the tests here.
- The memory disk checks six crash-safety rules by default, on changing calls, without a test
  flag. New names cannot reuse crash-possible names, except `justsearch-index.new` when every
  crash-possible version and its replacement contain only a marker prefix. Current and crash-possible newest commits
  protect their list and dependency inodes from writes (including aliases), and their names
  from removal. A published list must decode with a valid checksum, be flushed, name only
  flushed files with saved names, and have a number above every live or crash-possible list.
  The marker must be saved before other names are added; its inode cannot be changed or its
  name removed. A violation panics with the rule number, disk method and file name. The
  checker uses the format ceilings rather than a reader's chosen opening bounds.
  Tests that deliberately construct disk-model fixtures, old forms or damage use explicit
  `disk.fixture()` operations. That raw handle does not implement `Disk`; passing the original
  memory disk to a reader or writer always keeps checking enabled. Fixture operations preserve
  the same fault plan, trace positions, locks, statistics and unsaved changes.

## The table in levels

- **Levels.** Every table file belongs to a level, 0 to 63. Level 0 holds the files commits
  write, one per commit that changes the table, in order of age; their key ranges may overlap.
  In every level from 1 on, the files are in key order and their ranges do not overlap. A key
  is looked up in level 0 from the newest file to the oldest, then in level 1, 2 and so on:
  in level 0 every file whose range holds the key is asked, in a further level the one file
  whose range holds it. The first file that holds the key decides; a deletion there means
  the key is absent.
- **A step is bounded.** One call of upkeep does one step. A step reads its input files block
  by block and writes its output one file at a time: it never holds a whole input file, and
  never more than one output file, in memory. No table operation (get, range, commit, step,
  full check) asks the disk for more bytes in one read than one block or one file's index
  section. A file written into a level from 1 on holds at most `table_file_bytes` of blocks
  (their checksums counted) plus one entry.
- **The files a lookup considers do not grow in proportion to the table**: those of level 0
  (kept below the trigger by upkeep) and one per further level.
- **A bounded cache.** A reader keeps the index sections it has loaded up to `cache_bytes` and
  drops the least recently used beyond it; the one in use is always kept, so with a bound of
  zero it holds one. A section counts as the bytes it has in its file, filter and checksum
  included. A writer's commits carry the cache over for the files that stay. Answers are the
  same whatever the bound. A range and a step of upkeep hold the index section of each file
  they are walking for as long as they walk it, outside this count: for a range every file
  of level 0 and one file of each further level at a time.
- **The filter is saved in the file**, in its index section: a reader in another process, a
  reopened writer and an index section loaded again all have it. 16 bits for every hashed
  item, eleven probes. The hashed items of a file are each of its keys (deletions too) and,
  for each key that points to a record, also the first 33 bytes of that key (the byte `01` and
  the fingerprint), so that "the records of this content" is answered by the filter as well.
  A question for an absent key asks the filter of each file it considers; about 1 in 2,000 of
  such answers is wrong per file and costs the read of one block.
  A prefix lookup with at least eight bytes after the fingerprint also remembers a
  64-bit mask per checked block in the loaded index, hashing those eight bytes for all
  its record keys, including deletions. The first request reads the ordinary block.
  A later request can skip it only when its bit is absent. A collision costs a read.
  This transient hint never reads ahead, survives no eviction and is not used by
  full checks or ordinary ranges. No mask is written to disk.
- **Deletions go.** A step that writes into a level below which no level holds a file drops
  deletions. A file whose entries are deletions by half or more triggers work even if
  the level is otherwise below target. A small level-0 merge keeps all winning deletions
  and never leaves a file that is itself half deletions or more.
- **Opening** a reader reads the commit list and nothing of the table. A writer's opening
  reads, besides, the 60-byte header of each table file (to tell another form apart).
- What a commit's list costs grows with the number of files it names (about 250 bytes per
  table file, 60 per record file): this stays, with the design's choice of one list per
  commit (D6).

The target of level n (n from 1) is `table_file_bytes` × `run_fanout`^n, counted in the files'
lengths. One call of upkeep does the first of these that is due:

1. **A push from a level over its target**, the lowest such level from 1 to 62: of its files
   the one with the fewest bytes of overlapping files in the next level (among equals the
   first by key).
2. **A step from level 0**, when it holds `level0_files` files or more, or a file that is
   mostly deletions: take its oldest files, as many as fit `upkeep_bytes` (at least one).
   Usually merge them with every file of level 1 their keys overlap, into level 1. Level 1
   is at or below its target then (rule 1 comes first).
   One exception avoids rewriting a large base for a few recent changes. If every level-0
   file fits, there are at least two, the trigger exceeds one, and their overlap in level 1
   costs more than four times their combined length, try merging just the changes into
   one level-0 file. Both the combined inputs and that file must fit 1/32 of the
   overlapping base bytes, clamped to 64–256 KiB and never above `table_file_bytes`.
   These thresholds are guesses, limiting how much a reader can owe to the extra
   file even for a big base. The usual file and index bounds apply. A deletion majority or
   tie in the result rules it out. A rejected trial writes nothing and takes the ordinary
   route; a successful one is still a `level0` step, counting only the files it touched.
   No partial set is folded: it cannot take precedence over newer commits.
3. **A push for deletions**: the first file of a level from 1 to 62 whose entries are
   deletions by half or more.
4. **A record file written again** without its removed records (as before).
5. **Small record files joined**, when at least `join_files` record files are at most half of
   `record_file_bytes` long: the first of them that fit one file together. Every commit with a
   record makes a file, and a store holds at most `max_files`.

A push merges one file X with the files of the next level its keys overlap, as many as fit
`upkeep_bytes` (at least the first, where there is one). Where an overlapping file is left
out, the step ends at that file's first key: what X holds from there on is written as a new
file into X's own level, in X's place, and a later step takes it. A push into a level that
holds nothing in X's range still writes X anew there (no file is moved by renaming). Level
63 has no target and nothing is pushed from it. `more=0` means none of the four is due.

Removed or changed by this, against the store as first built (2026-11-14): files were merged
whole in memory, in tiers of similar size, and a group above the budget was never merged, so
memory grew with the index (403 MiB live at a million files, all in that merge), files piled
up (27 there) and deletions in them stayed. Filters lived in memory only.

## `storetool`: the store driven from outside

An example program of the part (`crates/store/examples/storetool.rs`), not part of the product.
It is the store's interface for checks that need real processes and the real disk. It adds no
behaviour of its own: each command is one call of the store's interface.

Run the release example from the repository root with the path to an empty directory.

```sh
cargo build --offline --release -p jsr-store --example storetool
target/release/examples/storetool path/to/empty-directory figures 1000000
```

`storetool <dir> writer [--stop-after-disk-ops N]` and `storetool <dir> reader [--no-pin]`
read commands from standard input, one per line, and answer each on standard output with one or
more lines, flushed after every command. Keys, values, records and piece content are lower-case
hexadecimal; an empty byte string is written `-`. On end of input the program closes the store
and exits 0.

Opening answers one line first: `open <commit number>` (0 for an empty store), or an error.

Errors are one line `error <kind> <message>` with kind one of: `refused` (the folder is not the
store's), `locked` (another writer), `damaged`, `gone` (the reader's commit is gone), `full`,
`form` (another store form), `io`, `usage`. After an error on opening the program exits 1.
After `damaged` on a read the program goes on.

Writer commands:

| Command | Answer |
|---|---|
| `put <key> <value>` | `ok` |
| `del <key>` | `ok` |
| `rec-add <record>` (a whole record in the lasting form) | `ok` (also when a record with that key is already held: the first stands) or `error damaged ...` if it is not a whole record |
| `rec-del <record key>` | `ok` |
| `piece-add <name> <bytes>` | `ok` |
| `piece-del <name>` | `ok` |
| `commit` | `committed <n>` |
| `upkeep` | `upkeep <n> more=<0 or 1> step=<none, level0, push, deletions, records or join> from=<level or -> inputs=<n> outputs=<n> input-bytes=<n> read-bytes=<n> written-bytes=<n> merged-runs=<n> rewritten-records=<n>`: the commit number it made, or the current one if nothing was due; whether work remains; the step; the level a table step took its file from; table files read and written and the lengths of those read; bytes by the disk's count; `merged-runs` equals `inputs` |
| `rewrite` | `rewrite <n> more=0 step=<rewrite or none> inputs=<n> outputs=<n> input-bytes=<n> read-bytes=<n> written-bytes=<n>`. Reports the new commit number, or the current one with `step=none` when the table has no files. Counts table files read and written, the lengths of the inputs, and bytes read and written by the disk's count. |

What a writer staged is visible to nobody, itself included, before `commit`. A commit with
nothing staged still increments the commit number.

Read commands, for writer and reader alike; a writer reads its last commit. A range whose
start is not below its end is empty, and a zero limit gives no entries:

| Command | Answer |
|---|---|
| `commit-number` | `commit <n>` |
| `get <key>` | `value <value>` or `none` |
| `range <start> <end> [<limit>]` (start included, end excluded; `-` for no bound) | `kv <key> <value>` per entry in order, then `end <count>` |
| `rec-get <record key>` | `rec <record>` or `none` |
| `rec-list <prefix of a record key>` | `key <record key>` per record in order, then `end <count>` |
| `pieces` | `piece <name> <length>` per piece in order of name, then `end <count>` |
| `piece-read <name> <offset> <length>` | `bytes <bytes>` or `none` (no such piece); reading past the end is `error usage` |
| `dump` | every `kv`, then every `rec <record>`, then every `piece <name> <length> <sha-256 of its bytes>`, each group in order, then `end <commit number>` |
| `check` | `ok <commit number>` after reading and verifying every byte the commit names, or `error damaged ...` |
| `files` | `file <role> <name> <length>` for every named file, role `commit`, `run`, `records` or `piece`, in name order, then `end <count>` |
| `levels` | `table <level> <name> <length> <entries> <deletions> <first key> <last key>` for every table file, by level, level 0 oldest first, further levels by key; then `end <count>` |
| `cache` | `cache bytes=<n> bound=<n> indexes=<n>`: the index sections this reader holds |
| `stats` | `stats read-bytes=<n> written-bytes=<n> flushes=<n> disk-ops=<n> largest-read=<n>` since opening, as counted by the disk interface; the last is the most bytes asked for in one read |

`--stop-after-disk-ops N`: the process ends itself abruptly (as if killed, with no cleanup) at
the moment it would make its N-th call to the disk interface that changes something, counted
from opening. This makes "a stop at every disk operation" reachable on the real disk without
depending on timing.

`--no-pin`: the reader cannot take the commit's lock, as on a system where the lock does not
hold (the tool wraps the disk interface so that taking a shared lock answers "not supported";
the store itself has no such option).

`--small`, for writer and reader: everything that depends on size is set low, so that a few
dozen commands reach it: a step from level 0 is due after three commits, a table file is full
after a kilobyte, a record file after a few kilobytes, a rewrite of a record file is due as
soon as a record in it was removed, and the cache holds a few index sections.

`--set <name>=<value>`, for writer, reader and figures, after `--small` if both are given: one
option of the opening, by name: `block-bytes`, `run-fanout`, `level0-files`,
`table-file-bytes`, `upkeep-bytes`, `cache-bytes`, `record-file-bytes`,
`rewrite-dead-bytes`. `run-fanout` sets `level0_files` to the same value, as when the two
were one option; `level0-files` after it sets that one alone. A value above its
ceiling and the values named under the bounds as unusable are `error usage` at opening; every
other value is accepted. No
accepted value makes a commit or a step fail later on the bound of an index section or of a
file: see "What is stored and the bounds" there.

`figures <entries>` builds a store with that many table entries (keys shaped
like paths of 40 to 120 bytes in folders of 1,000, values of 100 bytes) and prints, each with
bytes read and written as counted by the disk interface and with the time taken: the build; the
store's size; 100 small commits of ten replacements each (middle and slowest); opening a
reader; one get; a range of 1,000; and the upkeep it ran: after the build and after every
commit, steps until none is due, with their number, the largest single step, the files and
bytes of each level, the cache and the disk's counts. The lines `upkeep-build` and
`upkeep-small-commits` split that upkeep between the steps run after the build's commits and
those run after the 100 small commits; the `upkeep` and `largest-step` lines are the totals of
both. `--set` options follow the entry count. Nothing in it is judged.

## Rewriting the whole table

`Writer::rewrite_table(&mut self) -> Result<Upkeep>` walks the newest commit's table in key
order, including the caller's rows and the store's record pointers. The newest entry for
each key wins. It skips deletions and writes the surviving entries into new files in
one level: the shallowest from level 1 whose target holds the summed lengths of the files
it read. That spares a large table being pushed down level by level afterwards; a table
whose rewritten files come out just over that target is still pushed once. It publishes one commit that replaces every earlier table file in the list, so
each physical entry in the new table is a live answer. Record files, pieces and all read
answers stay the same. Staged changes take effect at the next ordinary commit.

The rewrite uses the same input memory as a range walk, with an index section and one
block for each file being walked, plus the output file being built and the commit list.
Time scales with the input table size and bytes written scale with the live table size.
The rewrite runs as one step without the `upkeep_bytes` bound. If the new list exceeds
`max_files` or `max_manifest_bytes`, it returns the usual usage error and leaves the
previous commit in place.

A stop leaves either the previous commit or the complete new commit. The next writer
removes files that no commit names and can run the rewrite again. A reader that pinned
the previous commit keeps its files and answers. Those files become eligible for normal
cleanup after the reader releases its pin.

## `recordtool`: the record form driven from outside

An example program of the part `record` (`crates/record/examples/recordtool.rs`).

`recordtool read <file>` reads a record file from start to end with the part's own reader and
prints, per record, one line `record <offset> <key> <kind> <form> <sha-256 of the whole
record>`, followed for a record of a kind and form the program knows by one line `part <name>
<bytes>` per part it knows, in order, and `skipped <name>` per part it does not know; for a
record it does not know, `unknown`; for a record with a right checksum that is not in its
kind's form, `not-in-form <what>`. At the first damage it prints `damaged <offset> <what>` and
stops with exit status 2 (a wrong file header is `damaged 0 ...`); otherwise `end <count>` and
exit status 0. Hexadecimal as above.

`recordtool copy <file> <new file>` writes a record file holding the same records, copied
without looking inside them. (An example program may write a file outside the index folder;
the part itself writes none.)

## Planted faults

The part `store` has a Cargo feature `planted`, off by default and switched on by no other
part. It also enables `record`'s `planted` feature. Built with it, the store reads the environment
variable `JSR_PLANT` at opening; its value names one fault committed on purpose. Without the
feature no such code is compiled in. Each fault below fails a test of its named scenario;
coverage is per scenario, not per assertion. Test names belong to `store` unless marked `record`.

| Fault | Scenario | Test that catches it |
|---|---|---|
| `merge-keeps-deleted` | A3 | `merge_preserves_untouched_and_deletion` |
| `merge-keeps-older` | A3 | `merge_preserves_untouched_and_deletion` |
| `publish-before-flush` | A4, A5 | `all_operations_first_creation_and_commit` |
| `checksum-unchecked` | A6 | `damage_in_each_piece_block_is_detected_on_read_and_check` |
| `range-skips-first` | A3 | `seeded_table_and_snapshot_model` |
| `recovery-removes-named` | A4 | `portioned_piece_fault_at_every_input_operation` |
| `merge-loses-untouched` | A3 | `merge_preserves_untouched_and_deletion` |
| `rewrite-misplaces-record` | A2, A3 | `records_pieces_first_stands_and_upkeep` |
| `rewrite-keeps-old-run` | P1-2 | `rewrite_replaces_all_old_runs` |
| `rewrite-keeps-deletion` | P1-2 | `rewrite_drops_all_deletions` |
| `commit-lock-not-taken` | A7 | `pinned_reader_and_gone_without_pin` |
| `record-key-unchecked` | A6 | `pointer_to_other_valid_record_is_refused_by_key` |
| `record-checksum-unchecked` | A1 | `record`: `outer_form_and_unknown_parts` |
| `reader-writes-folder` | A8 | `reader_leaves_folder_unchanged_with_and_without_writer` |
| `writer-lock-not-taken` | A9 | `same_process_second_writer_is_refused_without_changes` |
| `foreign-folder-accepted` | A10 | `foreign_folder_is_refused_unchanged` |
| `length-unbounded` | A11 | `run_index_bound_is_checked_before_reading` |
| `sum-unchecked` | A11 | `wrapped_piece_lengths_are_damage_under_every_bound` |
| `cleanup-before-names-saved` | A15 | `kill_after_the_switch_then_power_loss_during_cleanup` |
| `lock-before-marker-saved` | A15 | `stop_then_restart_then_power_loss` |
| `filter-forgets-keys` | R1.3, C5 | `present_keys_old_runs_filters_and_removals` (assertion `R1.3 filter retains record prefixes`) |
| `filter-not-asked` | R1.1, C5 | `absent_lookups_skip_written_runs_and_upkeep_output`, `absent_keys_read_no_block_in_levels` |
| `filter-not-saved` | C5 | `absent_keys_read_no_block_in_levels` (the reopened writer) |
| `level-order-reversed` (a deeper level wins a lookup) | C1 | `a_table_in_levels_equals_a_plain_table` |
| `remainder-lost` (what a cut push left of its file) | C1, C6 | `a_table_in_levels_equals_a_plain_table` |
| `overlap-missed` (an overlapping file left out of a push) | C1, C2 | `a_table_in_levels_equals_a_plain_table` |
| `cache-unbounded` | C3 | `a_table_in_levels_equals_a_plain_table` (assertion on the cache) |
| `first-creation-unguarded` | C8 | `two_writers_at_the_first_creation` |
| `first-file-gone-is-failure` | C8 | `two_writers_at_the_first_creation` |
| `index-bound-not-kept` | C11 | `a_file_ends_before_a_bound_of_its_form`, `seeded_bounds_fail_no_commit_and_no_step`, `every_stop_where_a_bound_ends_the_files` |
| `store-open-follows-link` | C12 | `a_link_in_a_file_s_place_is_not_followed` |
| `index-open-to-others` | C13 | `what_the_store_creates_is_for_its_owner_only` |

With the table in levels the three merge faults mean: `merge-keeps-deleted`, a deletion is
dropped while a deeper level still holds the key; `merge-keeps-older`, the older of two
entries for a key survives a step; `merge-loses-untouched`, a step drops a file it did not
read. Each fails `a_table_in_levels_equals_a_plain_table` besides the test named above.

`tools/planted.sh` runs both parts' tests once per fault and exits 0 only if every run failed
an actual test, naming the first failing test per fault. A failed build does not count.
To run one: `JSR_PLANT=<name> cargo test --offline -p jsr-record -p jsr-store --features jsr-store/planted`.

## Rust interface, limits and chosen defaults

`Writer::open(Arc<dyn Disk>, Options)` owns the writer lock until dropped.
`Writer::open_checked(disk, options, check)` is the same opening with `check` given a reader of
the last complete commit once the lock is held, before recovery or cleanup. In a folder that
already holds a store, a refusal from `check` is returned with every file as it was; an
empty or new folder is first made a store, as by `open`. Its staging calls
return errors immediately for malformed inputs. `reader()` borrows its last committed reader;
`Reader::open` opens an independent snapshot, also while a writer replaces the commit: a
listing that shows none, or whose commit has gone, is taken again.
`files()` returns that snapshot's inventory.
`Kind` distinguishes the errors listed for the example above; invalid caller input is `Usage`.
Any commit, upkeep or table rewrite failure disables that writer and its reader before
returning. A disk failure during streaming piece creation also disables it. Shared locking
unsupported by a disk gives an unpinned reader.

`Writer::check_put(&self, key, value_len)` says whether `put` would admit a row with this key
and a value of this length, by the checks `put` itself makes, in its order and with its
errors: the writer still usable, both lengths below `max_item_bytes`, and the row fitting a
table file by itself with that file's index (`max_index_bytes`, `max_file_bytes`; a row below
the item bound can still fail these). `value_len` must be a length a value can have (at most
`isize::MAX`); nothing is promised for a larger number. It stages nothing: a caller that
must write several rows or none asks for each first.
`Reader::max_item_bytes()` returns the item bound in effect.

`Reader::range_page(start, end, after, limit, bytes) -> (rows, more)` reads rows of
`[start, end)` in key order: from `start`, or, when `after` is given and not below `start`,
from the first key after it (an `after` below `start` is ignored). `start`, `end` and `after`
must each be shorter than `max_item_bytes`, also when nothing can be returned; a key of the
greatest allowed length works as `after`. It returns a `Result`: a key at or over the bound gives a
usage error, then a reader that is disabled, or unpinned with its commit gone, gives its
error, in every case below. With `limit` 0 or an
empty or inverted range the answer is no row and `more` false. Otherwise a page takes rows until it holds `limit` of them or
the bytes charged for the rows already taken reach `bytes` (a row is charged its key, its
value and one byte): the test is made before each row, so the first row is returned whatever
its size, also with `bytes` 0, and the last row of any page may pass the budget. `more` tells
why the page ended: false when the range was exhausted, true when a limit ended it, also when
the row just returned was the last, so the next page can be empty. The next page is asked for
with the last returned key as `after`; across the pages of one reader no row is skipped or
returned twice.

`Stats` counts `read_calls` beside `read_bytes`; both count reads that succeeded.
`Disk::read_page` is the read of a table block on behalf of a range walk (its default is
`read`). `RealDisk::measure_pages()` starts, or starts again from zero, a count of those
block reads that succeeded, and `page_counts()` returns how many there were and how many
distinct blocks were read more than once ((0, 0) before a count was started). Nothing calls
`page_counts()` but the engine's timing example, and none of these counts changes an answer.

`add_piece_from_reader(name, length, source)` reads sequential portions with at most one block
of input buffered. It creates an immutable staged piece; it becomes visible only at commit.
The source must yield exactly the requested length; extra source bytes are not consumed.
A staged piece survives upkeep in the same writer; dropping the writer leaves it for recovery.

All defaults are guesses, not measured safe limits. `Options` is supplied at opening:

| Option | Meaning | Default | `small()` | Inclusive ceiling |
|---|---|---:|---:|---:|
| `block_bytes` | target block bytes | 16 KiB | 256 | 2^32 - 2 |
| `run_fanout` | how many times larger each level's target is than the one above | 4 | 3 | 2^32 |
| `level0_files` | files in level 0 that make a step due. Except for the small merge above, a step from level 0 writes again every file of level 1 its keys overlap, so a caller whose commits are small against `table_file_bytes` sets this higher; a lookup then looks into that many files more | 4 | 3 | 2^32 |
| `table_file_bytes` | target bytes of the blocks of a file written into a level from 1 on | 4 MiB | 1 KiB | 2^48 |
| `cache_bytes` | bound of the index sections a reader keeps | 32 MiB | 4 KiB | 2^48 |
| `record_file_bytes` | target record-file bytes | 4 MiB | 1 KiB | 2^48 |
| `rewrite_dead_bytes` | dead bytes prioritizing a record rewrite | 1 MiB | 1 | 2^48 |
| `join_files` | small record files that make joining some due | 1,024 | 1,024 | none |
| `upkeep_bytes` | most bytes a step takes of level-0 files, and of files of the level a push writes into; also the largest record file a rewrite takes | 128 MiB | 2 MiB | 2^48 |
| `max_item_bytes` | maximum item / record bytes | 64 MiB | 1 MiB | 2^32 - 2 |
| `max_file_bytes` | maximum physical file bytes | 16 GiB | 16 MiB | 2^48 |
| `max_manifest_bytes` | maximum commit-list bytes | 16 MiB | 1 MiB | 2^48 |
| `max_index_bytes` | maximum bytes of a table file's index section, filter included | 64 MiB | 1 MiB | 2^48 |
| `max_files` | maximum files named by one commit | 65,536 | 4,096 | 2^32 - 1 |
| `open_attempts` | attempts to open amid concurrent retirement | 32 | 32 | 2^32 |

Both opening paths validate these limits before calling the disk, returning `Usage` for an
excessive or unusable value. The named constants `BYTE_CEILING`, `ITEM_CEILING`,
`COUNT_CEILING` and `FILE_COUNT_CEILING` in the part define these ceilings. The two narrow
byte ceilings leave room for framing and the deletion sentinel in the u32 forms; the file
count must fit u32. The other ceilings bound individual arithmetic operands, with checked
arithmetic or preceding range comparisons guarding their combinations.

Unusable values: `block_bytes` below 64 (minimum block target) or above `max_item_bytes`
(readable block content); `run_fanout` below 2 (levels must grow); zero `level0_files` (a
step would be due with nothing to merge); `table_file_bytes` below
64 or above `max_file_bytes`;
`record_file_bytes` below 8 (the file header), above `max_file_bytes` (readable output), or
above `upkeep_bytes` (rewritable output); `max_item_bytes` below 256 (internal keys and
pointers); zero `max_files` (no file can be named), `open_attempts` (no opening attempt),
`upkeep_bytes` (no upkeep input), `max_file_bytes`, `max_manifest_bytes` or `max_index_bytes`
(no readable nonempty form). Zero `rewrite_dead_bytes` remains valid: prioritize any dead
bytes. Zero `cache_bytes` is valid too: the reader then holds the one index section in use.
Positive bounds may deliberately reject larger existing files.

What is stored and the bounds. No commit and no step fails on `max_index_bytes` or
`max_file_bytes`: a table file ends before the entry that would take its index section or
its length past the bound, whatever `table_file_bytes` says, and a commit whose rows do not
fit one file writes several files of level 0. What could not stand in a file by itself is
refused with `usage` where it is staged, and the writer stays as it was: a row whose key is
so long that the index section of a file holding it alone would pass `max_index_bytes` (it
names the key twice), a row that alone would make a file longer than `max_file_bytes`, a
record longer than a file may be, a piece whose file would be longer than `max_file_bytes`. (So a bound set
below what the shortest row needs, 72 bytes of index section and 173 of file, is accepted at
opening and refuses every row.) Two bounds are
met by how much is stored, not by any one value: more files than `max_files`, or a commit
list longer than `max_manifest_bytes`. The commit or step that would pass one of them fails
with `usage`, the last commit stays as it is, and the writer ends as after any failure; a
store that has reached one of them grows further only once upkeep has made fewer files of
it, or with a larger bound. Planted fault:
`index-bound-not-kept`.

An item must be strictly smaller than its bound. Namespaced table keys add one byte, so the
on-disk decoder accepts a field equal to the bound. A record must also fit an upkeep input
(with eight record-file header bytes); a record exceeding the target record-file size gets its
own file. Caller limits must allow reading files already in that store. Small limits can reject
an existing store as damaged for exceeding them. No operation relies on time or the network.

An upkeep call does one step, as "The table in levels" says. A record rewrite takes a file
with dead records, first one at the dead-byte threshold; its output, pointer lookups and
commit metadata add work beyond the file's bytes. A record file too large for the caller's
upkeep limit cannot be rewritten: use consistent opening limits.
Pinned old commits may retain additional files; `files` lists exactly the reader's own commit.

## Rebuildable disk forms (commit list and table files: form 2; pieces: form 1)

Everything below may change in another store form; the lasting record form cannot. Integers
are unsigned little-endian. SHA-256 is always all 32 bytes. `blob` means a u32 byte length and
those bytes. Every length/count is checked against remaining file bytes and the opening
limits before allocating the described data. File names are restricted to a single component,
never a path. Read operations reject symlinks (see the promises for how). Creates use
exclusive creation; appends and
flushes use the original newly-created handle, never a writable reopen by name.

- Marker: exactly the lasting-form protocol; trailing bytes ignored. `writer-lock` and
  `pin-<20-digit commit>` are complete empty regular files created by the writer. Only newly
  created lock files are flushed; existing locks are opened without creation or truncation.
- `commit-<20-digit number>`: magic `JSCOM001`, u32 form 2, u64 commit number;
  u32 table-file count, each: a file descriptor, u32 level (0 to 63), u64 entries (at least
  1), u64 deletions among them, blob first key, blob last key; u32 record-file count, each a
  descriptor then u64 dead record bytes; u32 piece count, each blob logical name, descriptor,
  u64 logical content length; SHA-256 of everything before it. A descriptor is blob filename
  and u64 physical length. Names are unique. Table files appear by level; within level 0
  oldest to newest; within a further level by first key, and there each file's first key is
  above the last key of the file before it. A list that breaks any of this is damage. The
  full check compares entries, deletions, first and last key with each file's content. It
  cannot see which of two files of level 0 is the older, or which level a file belongs to,
  where the list's own rules still hold: a list that passes its checksum and says such a
  thing falsely is not found, and a get may then answer with the older of two values. Only a
  writer can make such a list; damage to the disk cannot.
  Record files begin `rec-`, table files `run-`, pieces `piece-`. Data names contain the
  creating commit and a unique sequence; streaming pieces use `stage` and a writer sequence.
  The temporary commit-list name is the final name plus `.new`; a hard link publishes it
  exclusively.
- Table files: 60-byte header: `JSRUN001`, u32 form 2, u64 index offset, u64 index byte
  length, SHA-256 of the preceding 28 bytes. Then adjacent blocks, then the index section. A
  block consists of ascending entries and a checksum: blob key followed by u32 value length
  and value bytes; length `0xffffffff` instead means deletion. Keys are unique. The index
  section is u32 block count, each blob first key, blob last key, u64 block offset, u64
  physical block length; then the filter: u64 number of bits m and ceil(m/8) bytes; then a
  checksum over the section. Blocks cover exactly the bytes between header and index, in key
  order. A block is at most twice the item bound plus target block size plus 64 bytes,
  allowing one large entry. The index section is read by position on first use and cached up
  to the bound; opening reads none. A get finds the block by binary search; a range merges
  lazy cursors, one per file of level 0 and one per further level.
  *The filter.* The hashed items of a file, in the order of its entries: each key as stored
  (with its first byte, `00` or `01`), and after each key that begins with `01` and has at
  least 33 bytes, its first 33 bytes. m = 16 × the number of hashed items, counted with
  repetitions (a file has at least one entry). The hash of an item is FNV-1a over its bytes
  with 64 bits (offset basis `cbf29ce484222325`, prime `100000001b3`), then the finishing
  steps of splitmix64: x ^= x >> 30; x *= `bf58476d1ce4e5b9`; x ^= x >> 27; x *=
  `94d049bb133111eb`; x ^= x >> 31. With h that hash and d = (h rotated left by 32) | 1,
  probe i (0 to 10) is bit (h + i × d) mod m, all arithmetic wrapping at 64 bits; bit n is
  bit (n mod 8), counted from the least significant, of byte n / 8. Unused bits of the last
  byte are zero. The full check builds each file's filter again from its entries and reports
  a difference as damage.
- Table namespaces: byte `00` followed by a caller key stores table values; byte `01` followed
  by a lasting record key stores blob record filename, u64 offset, u64 whole-record length.
  Callers cannot write internal keys through table operations. A lookup verifies record-file
  length, header, outer record form, checksum, exact framing and requested key.
- Record files are precisely `JSRECS01` and whole lasting records back to back, with no private
  index, padding or trailer. Dead records remain until a rewrite. Removal counts their whole
  byte length in the commit list; rewrites retain only pointers currently naming that file and
  offset, copying bytes unchanged and committing all replacement pointers together.
- Pieces: 56-byte header: `JSPIE001`, u32 form 1, u64 logical length, u32 content block bytes,
  checksum of the preceding 24 bytes. Each following block has up to that many content bytes
  and its own checksum, with no padding; all except the last are full. Offset reads calculate
  physical positions, verify each touched whole block and return only requested bytes. Empty
  pieces still have and verify the header. Logical and physical lengths must agree exactly.

The directory is flushed once data files, their names and the complete pin file are durable,
then the list is hard-linked, then the directory is flushed before acknowledgment. Recovery
keeps all files referenced by retained commit lists. Retirement takes an old commit's lock
exclusively, removes and durably flushes its list first, then deletes unreferenced files and
flushes the directory again. A crash during cleanup cannot resurrect a named missing file.
A writer flushes the directory before its opening cleanup removes anything: a writer that ended
without a power loss may have left name changes unsaved, the newest list's link among them, and
a list that a power loss could still leave as the newest is never removed. For the same reason
a writer that finds no lock file flushes the directory before it creates one: the marker it
sees may be unsaved, and a power loss that kept the lock file and lost the marker would leave
a folder that every later opening refuses.

## Checks and figures

`cargo test --offline -p jsr-store` runs fixed-seed model checks and exhaustive operation-index
fault sweeps on seeded mixed streams, starting empty and with history, including replacements,
deletions, records, streamed pieces, steps of the table and record rewrites. At every stop they try
every state a power loss can leave (see the memory disk above), not a sample: a stop with more
than 4,096 states fails the test and names the stop. (Until 2026-11-14 the sweeps tried eight
seeded states; all four mixtures lost the fourth of four unsaved name changes, so a commit
with exactly four went unchecked for a missing folder flush before the switch.
`four_unsaved_names_at_publication` is that case.)
A second sweep ends the writer at every operation without losing anything, opens a new writer and
loses power at every operation of that opening, again in every state (A15). Faults
include partial create/append, write errors, file and directory flush errors, and full disk.
Every recovery must be a complete permitted commit; damage is never accepted as recovery.
Recovery compares the whole table, every record and piece, and the commit number with a plain
model. It checks exact cleanup and an unchanged second recovery. The format checks mutate
all 43 store length/count fields with checksums repaired and assert bounded disk requests,
using default/small limits, each byte ceiling with necessary companion limits, and all ceilings.
Wraparound inputs and committed run, piece and commit-list trailers are checked explicitly.
Tests use Cargo's default test profile, with overflow checks enabled; hostile lengths must
report `Damaged` without a panic. The supplied independent checks also run release builds with
overflow checks disabled. Every store and record planted fault that `tools/planted.sh` names must fail an actual
test, and `publish-before-flush` must also fail `four_unsaved_names_at_publication` by itself. Separate
checks cover unknown forms, redirected record pointers, portioned pieces and writer collisions.
`tools/planted.sh` requires actual failing tests for every named fault, not just a failed build.
`tests/levels.rs` holds the checks of the table in levels, with triggers so low that a few
hundred small rows reach five levels: a seeded stream of 150 rounds against a plain table
(gets, ranges with any bounds, records, pieces, the full check and what the commit list must
say, after every commit and every single step, in the writer, in a reader opened apart and
after reopening), in which every step is judged against its bounds, the cache against its
bound, and every read of a table file against "one block or the file's index section"; the
stream must show a step from level 0 that leaves newer files, a push that writes three files
or more, a push cut at the budget, a push for deletions and a record rewrite. A second test
takes the state right before a step of each of those five kinds and stops the writer at every
disk operation of its opening and the step, in every state a power loss can leave, with
failed writes, failed flushes and a full disk; what is found must be the content of before,
undamaged, and upkeep must go on from there. Others: nine tenths of the keys deleted and
their bytes gone; everything deleted and no table file left; absent keys answered without the
read of a block in a store of five levels and more than 24 files, by a reopened writer, a
reader opened apart and a reader with a cache of 1 KiB; a reader keeping its commit through
100 further commits with their steps. `tests/creation.rs` runs two writers on one empty
folder, each in a thread, with a gate that decides whose disk operation comes next: the first
does i operations, the second j, then each goes on to its end or dies there, for every i and
j (1,764 courses); never two writers, no failure but "locked", and after each course a writer
opens the folder in every state a power loss can leave. `tests/real.rs` puts a link to an
outside file in a table file's place, once still and once swapped back and forth 3,000 times
by another thread during reads, and looks at the permissions of what the store created.
`tests/forms.rs` also holds an index folder written by the store's earlier form
(`tests/data/form1`), which reader and writer must tell apart and leave unchanged.
`tests/lookups.rs` counts memory-disk reads for 1,000 absent table keys, record keys and
record prefixes (32 and 33 bytes) after three run-writing commits, after a full check,
after an upkeep merge, and with 24 runs that each span the whole range of keys; at least 95%
of each kind must cause no disk operation (R1.1).
It compares bytes read for a present key across further commits to catch reloaded indexes
(R1.2), and checks present keys, record prefixes and newer removals with filters, after
reopening without filters, and through a separately opened reader (R1.3).

The larger sweep uses the same checks with three stream seeds and eight rounds, in every state
at every applicable operation. The disk's own tests demonstrate independent appends and name
changes, the numbering of states against a count by hand, flush durability and midpoint cuts.

```sh
cargo test --offline -p jsr-store --test streams mixed_stream_faults_extended -- --ignored --exact --nocapture
```

Real processes and the full protocol are exercised by the slow check. Larger cost runs use the release example's `figures 1000000` invocation from
the command section above. The fixed workload builds once, runs 100 commits with ten
replacements, drains upkeep after the build and after each commit, and prints all figures
without thresholds. Tests never inspect these times.

### On Windows

The store's own tests run on Windows 11 in the project's machine (`tools/windows.sh -p
store`: NTFS, an ordinary folder, the ordinary user), the real-disk ones with Windows means
where they use Unix ones: helper processes started directly instead of through `sh`, a
junction instead of a symbolic link where the user may make one. What holds there, as shown
by them: creation, commits, upkeep, readers in other processes with their commit pinned,
one writer among processes (also with a creator killed during the creation), opening to
search that changes nothing, refusals at admission, a link or junction at a file's name
refused, stops at every changing call, damage and the earlier form.

Different from Unix:

- A lock on Windows binds every handle: no other process can read the bytes of a file that
  is locked alone. The store reads none of its lock files, but a creator holds the lock on
  its first file and on the marker while that is the same file: a writer or reader that
  opens then is refused as `locked` (on Unix it reads the file and waits on its lock or goes
  on).
- Whether a lock's name still leads to the locked file is told by the path the system holds
  the open file by (part `sys`, `same_file`).
- A file another program holds open without allowing its removal cannot be removed: the call
  that removes it fails with an `io` error, after the new commit may already be in place; a
  later writer finds a complete state and removes the file once it is released.
- Files take the access list of their folder; the owner-only checks are Unix only.
- Only the look before the opening guards a name against a link put in its place at that
  moment.

Not verified on Windows: symbolic links (the ordinary user cannot make one without Developer
Mode; the tests that need one are named in `tools/windows/left-out.tsv`, and junctions are
tested instead), power loss (a stop of the process is tested, not of the machine), and FAT or
exFAT volumes, which have no hard links, so that publication fails there with the system's
error and the previous commit stays served (shown on the memory disk only).

The store's own figures with the table in levels (2026-11-14; release `figures N`, real
disk, system load about 2 to 4), beside the store as first built (8141dfe).
The two builds differ: before, the workload staged all entries in one commit; now it commits
every 10,000 entries and runs upkeep after each commit, as the engine does. Nothing is a limit.

| Entries | | 8141dfe | Now |
|---:|---|---|---|
| 10,000 | peak memory of the process | 9,980 KiB | 10,204 KiB |
| | one get, bytes read | 95,582 | 58,624 |
| | upkeep in all: bytes read / written | 0.5 MB / 0.5 MB | 47.5 MB / 48.4 MB |
| 100,000 | peak memory | 76,760 KiB | 15,328 KiB |
| | one get | 258,153 | 110,082 |
| | upkeep in all | 0.5 MB / 0.5 MB | 124.9 MB / 127.6 MB |
| | largest single step: read / written | not printed | 18.9 MB / 19.4 MB |
| 1,000,000 | peak memory | 745,352 KiB | 22,128 KiB |
| | build, bytes written (now with its upkeep) | 191.6 MB | 679.3 MB |
| | opening a reader, bytes read | 393 | 11,370 |
| | one get | 2,242,806 | 110,131 |
| | a range of 1,000 | 212,469 | 397,969 |
| | upkeep in all | 0.5 MB / 0.5 MB | 476.3 MB / 487.9 MB |
| | largest single step | not printed | 7.6 MB / 7.8 MB |
| | table files by level | 5 files, no levels | 5 in level 1 (15.7 MB), 17 in level 2 (65.4 MB), 29 in level 3 (112.7 MB) |
| | largest single read | not printed | 93,720 bytes |

What they show: memory no longer follows the table (the store as first built held the whole
commit and every merge in memory; a commit still holds what it stages, so the caller's
commits bound it); a get reads one index section (about 94 KB for a file of 4 MiB, kept in
the cache afterwards) and one block, whatever the size; the price is writing: each entry is
written about three and a half times on its way down at a million entries, and a step from
level 0 writes level 1 again where the new keys spread over it (up to 19 MB here after four
commits of ten replacements each). Opening reads the commit list, which names every table
file. The literal output of the three runs is in the step's record.

The upkeep the 100 small commits cause, apart from the build's (2026-11-15; same command, real
disk, system load about 13 to 22), is what a caller that changes little at a time pays:

| Entries | `level0-files` | steps | read / written | largest single step, written | written per commit |
|---:|---:|---:|---|---|---:|
| 100,000 | 4 (the store's default) | 26 | 109.8 MB / 112.1 MB | 19.4 MB | 1.1 MB |
| 100,000 | 32 (the engine's) | 4 | 40.1 MB / 40.8 MB | 19.4 MB | 0.41 MB |
| 1,000,000 | 4 | 25 | 2.5 MB / 2.8 MB | 0.2 MB | 28 KB |
| 1,000,000 | 32 | 7 | 47.4 MB / 48.5 MB | 22.6 MB | 0.49 MB |

The split is by when a step runs, not by whose entries it merges: with 32, the build's last
commits stay in level 0 (all ten at 100,000, four at a million), and the first step after the
small commits merges them too, so the last column is an upper bound for the small commits. A
small commit's own writing, in the middle and slowest commits printed, was about 4 to 21 KB
(which commits those are depends on timing, so their bytes vary between runs). A step from
level 0 writes again the files of level 1 its keys overlap, so the cost follows where the
changed keys fall rather than the table's size: at a million with 4, each step's few commits
overlap little of level 1; with 32, the 32 commits' keys spread over most of it.

First-run engine figures after the in-memory lookup filters (2026-11-14; release
`enginetool figures N`, generated files, other work running; system load about 13 to 15).
Time and volume are reported, never thresholds:

| Files | 1f739fd first run | Current first run |
|---:|---|---|
| 10,000 | 2.76 GB read, 11 s | 41,895,194 bytes read, 7.3 s |
| 100,000 | 44.7 GB read, 146 s | 598,539,433 bytes read, 72 s |
| 1,000,000 | 1,057 GB read, 2,291 s | 21.3 GB read, 722 s (measured with the first form of the filter, 10 bits per entry; not measured again with 16) |

The tool's literal first-run lines:

```text
first run: read-bytes=41895194 written-bytes=40422316 seconds=7.264945 fingerprinted=10000
first run: read-bytes=598539433 written-bytes=475283728 seconds=72.342525 fingerprinted=100000
```

`/usr/bin/time` measured peak RSS of the whole figures process (all phases): 29,880 KiB at
10,000 files and 133,300 KiB at 100,000 files (1f739fd at 100,000: 131,552 KiB, measured by
the independent check).

Slow check: `sh crates/store/slow/run.sh <empty temporary folder> [--full]` from the root.
The sample uses fixed shorter histories, stop sweeps, process races and guarded hostile forms;
`--full` uses the full counts and adds million-entry figures (never judged).
A4, A6, C1-C3, C5, C6, G2 and index_bound read this part's layouts; C12 uses strace.
All builds, fixtures and logs stay in the temporary folder; missing tools fail their line.
