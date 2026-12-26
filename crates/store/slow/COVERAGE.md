# Check ownership

These are the store's checks by case. `record_form.py`
comes from `record/slow`; there is one copy. `form2.py` independently decodes the
store's documented current table, filter and commit-list forms.

## Small cases

All names below are in `tests/ported.rs`, except the record admission case.

| Case | Test name |
| --- | --- |
| A11 admission | `admission.rs: a11_record_admission_refuses_every_huge_length_before_allocation` |
| A8 | `a8_real_readers_change_no_names_sizes_or_bytes` |
| A9 | `a9_another_process_writer_is_refused_until_close_or_death` |
| A10 marker variants | `a10_marker_variants_are_refused_unchanged_or_keep_the_suffix` |
| A10 create links, setup S2 dangling lock | `a10_create_name_links_never_touch_existing_or_missing_targets` |
| OWN1 (a) | `own1_rejected_admission_and_abandoned_staging_leave_the_commit_intact` |
| OWN1 (c) | `own1_binary_keys_cycle_and_idle_upkeep_changes_nothing` |
| OWN2 and G1 | `g1_own2_real_invalid_options_make_no_disk_call_and_ceilings_work` |
| G3 | `g3_real_committed_trailers_and_short_record_files_are_damage` |
| C4 | `c4_real_deletion_drain_halves_table_and_clears_deepest_deletions` (144 of 160 keys deleted, three occupied levels) |
| C7 earlier form | `c7_real_earlier_form_is_distinct_and_unchanged` |
| C12 opened file kinds | `c12_every_opened_file_kind_refuses_links_for_reads_and_locks` |
| C12 late create collision | `c12_a_late_link_collision_cannot_write_outside` |
| C13 masks | `c13_masks_000_and_022_keep_every_file_private` |
| C13 absent folder | `c13_an_absent_index_folder_is_refused_without_creation` |
| lying_order assertion | `lying_order_checksum_correct_false_level_order_is_damage` |

`process_helper` is a child-process driver, not a separate behavior check. The real-disk
scenarios in this test binary run sequentially to keep process spawning separate
from file locks held by other scenarios. The
real-disk observer injects each create collision at the actual create/link call;
its `planted` assertion ensures no guessed name escaped the test. The same
observer detects out-of-file reads in G2. A refused admission is followed by
checks of the old commit, abandoned staging, reopening, and a valid commit.

## Slow lines

| Outside ID | Line / counts (sample; full) |
| --- | --- |
| A4 | `Suite.a4`: all changing operations during creation, commit and upkeep; SIGKILL seed 1701 × 2 per phase; seeds 1701 and 91021 × 5 per phase in full. Each stop reopens old or pending state and checks idempotent recovery. |
| A6 with C6 damage | `Suite.damage`: one sweep over every current data role, blocks, indexes, filters, flips/cuts, checksum-correct false metadata. Both modes use this small fixture. Reads store layouts. |
| A7 with setup P4 | `Suite.a7` and `replacing_readers`: pinned/unpinned processes, 12; 100 updating commits with writer restarts, 4; 16 publications in flight, then two reader processes through 16; 200 replacing commits. |
| C1 | `Suite.history`: two seeds (61453, 20261114), 40; 72 rounds and a deletion pass, all step shapes, plain model, independent table/filter/record/commit decoding. Sample uses six fixed range questions and sampled gets; full retains the whole query matrix. |
| C2 and C3 | Same C1 history, including step choice, bounds, remainder, reports, filters, cache and settled state assertions; no repeated history. |
| C5 | `Suite.c5`: 12; 30 commits × 40 table keys and records, warm indexes and saved filters in writer, separate reader and reopened writer. 128; 1,000 negative questions per kind per process; 95% must avoid block reads. |
| C6 steps/readers | `Suite.readers_through_steps`: 12; 100 updates under a pinned reader; `stop_sweeps` stops every changing operation for commit, level-0, push, multiple-output, cut, deletion and record steps, using C1's exact pre-step snapshots. |
| C8 | `Suite.c8`: two gated real writer processes on an empty folder, 8; 64 rounds, then a fresh writer/check. |
| G2 | `hostile.py` / `hostile.rs`: current-form field walker, repaired checksums, debug and release, a real-disk read observer, and a 1 MiB allocation allowance. Sample: maximal value, two option profiles; full: all original values and eleven option profiles. Commit entry/deletion metadata is checked by full check, since opening is lazy. Reads store layouts. |
| index_bound | `Suite.index_bound`: 4; 8 interleaving commits × 22,000 rows, four steps each, accepted 16 MiB table-file bound under a 1 MiB index bound. Reads the table header. |
| C12 syscall audit | `Suite.c12`: strace on writer and reader; every open inside the index uses O_NOFOLLOW or exclusive creation. Missing tool or tracing permission fails this line. |
| C10 measure | `Suite.figures`: 10,000 and 100,000 entries; full also 1,000,000. Prints figures and peak memory without performance thresholds; each kind of figure (level, largest step, open reader, get, range) must be printed. |
