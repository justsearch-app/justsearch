# jsr-wordindex

Pure word search, with no dependency on another part or external library. It opens no files
and reads no clock. `ReadAt` supplies an immutable length and exact reads by byte position;
`Sink` appends bytes. Both use `std::io::Result` so storage errors propagate unchanged inside
`Error::Io`. Implementations for byte vectors and slices are provided. A sink failure or a
limit error can leave partial output; the caller must discard it, never publish it as a piece.
The caller owns storage, checksums of storage, live/dead decisions, tokenization and query
parsing. No operating-system-specific calls are used.

## Inputs and answers

`build(&[Document], sink, limits)` accepts byte identities and two fields of `Word { text,
position }`. A field's exact length is its number of words, including repetitions, not the
largest position. Positions are u32, may have gaps, and are retained exactly; occurrences are
sorted per word. Repeated occurrences at an equal position are retained as counts. Empty
fields and empty identities are allowed; empty words and duplicate identities are errors.
Input documents need not be sorted. IDs in the resulting piece are zero-based in increasing
byte identity order. `Piece::document`, `find_document`, `document_count` and `term_count`
provide metadata and lookup without reading unrelated records. Build retains the supplied
batch's inverted postings in memory: admission and batch sizes belong to the caller.

`merge(&[View { piece, dead }], sink, limits)` writes just the live documents, in the same
form and byte order as a fresh build of those documents. `dead` is anything that answers
`Marks`: whether a document is marked, how many are, and whether any mark lies outside the
piece; a `BTreeSet<u32>` does, and a caller with many marks answers from its own storage
without building a set. A replacement must mark the old ID
dead. Live identities must be unique across the inputs; a duplicate is an error. Dead IDs
outside a piece are errors (looked for by merge; a search checks the count only). The merge holds old-to-new ID maps, output identity metadata and word offsets,
one document/dictionary head per input, and the current output list's directory. Identity
metadata occupies the same 16 bytes per document as the old start/end offset rows: a start
and the two lengths; ends are derived from the following start or the final identity end.
There is no additional document-sized lengths allocation. Each input
list cursor holds one document/count block, a 32-entry directory window and a 4 KiB position
buffer. Counts and positions are emitted separately: counting never decodes positions. A
probe for the first live posting suppresses vanished words. Document blocks are scanned
for output counts, then alongside positions. Positions are streamed once, with each frame's checksum verified at its end before the
merge can succeed. A failed merge leaves unpublished output for the caller to discard.
No input is changed.

`search(views, query, totals, limit)` answers across pieces together. `Totals` gives the live
document count and summed name/body word counts, maintained by the caller; search never
scans unrelated documents to learn them. The document count is checked against piece counts
minus dead IDs; exact summed lengths are the caller's responsibility. Dead words, frequencies
and lengths take no part. Words are ORed and deduplicated in first-occurrence order. Each
phrase must have at least two words, all included in `query.words`; every phrase must occur
at consecutive positions entirely in one field. Query splitting and the 32-distinct-word
limit belong to the caller. Engine chooses 32 of the first 256 distinct words for long
questions: closed-quote words first, then question frequency times live text-field rarity,
with absent text words last; it searches the chosen words in first-occurrence order (see
engine's README). Scores are the sum over query words and name/body fields of
`ln(1 + (N - df + 0.5)/(df + 0.5)) * tf / (tf + 1.2*(0.25 + 0.75*dl/avgdl))`, as in the
[measure C](../../docs/building-and-checks.md#measures-of-the-slow-check). There is no extra k1+1 factor. Results sort by decreasing score,
then increasing byte identity, and include input piece number and document ID.
`search_by` accepts a caller identity comparator for ties, applied before the result limit;
engine uses the path inside the folder, then the folder's path, without changing stored
identities.

Opening reads 36 bytes (magic and footer), regardless of piece size. Search binary-searches
the unchanged word directory. `document_frequencies(views, words)` returns one pair of live
name/body document counts per supplied word, including zeroes for absent words. Search uses
this same function. Each call costs one lookup per word per piece. Long-question selection
calls it for at most 256 candidates before search counts the selected words; short questions
make no selection call. With no marks it uses the two stored document frequencies;
otherwise it counts live documents by scanning document/count blocks, without positions.
Each list has one decoded block of at most 128 document/count pairs and a window of at most
32 directory entries. Lengths are read and checked 128 documents at a time. Identities are
read only when a document can enter the answer or tie at its last place. No positions are
read without phrases. A phrase candidate must first have every phrase word in one field and
be competitive by score; its position frames are verified in full before the requested
positions are decoded. Position bounds are checked once on entry to each immutable
frame, rather than reloading adjacent directory windows for each document. The common
case of seeking the current or next posting uses the already checked document block.
One document's positions per list, plus a 4 KiB input buffer, suffice;
no search allocation grows with a posting list's length. Query descriptors and at most
`limit` hits are retained across pieces.

Lists are visited in decreasing rarity weight. After `limit` phrase-qualified answers are
held, a suffix whose summed weights are strictly below the last score cannot produce a
competitive candidate alone. Its directories are sought only for candidates supplied by
the other lists. A candidate is abandoned if its partial score plus the remaining weights
is below the last score by a relative margin of 1e-9. Ties are always considered. Final
scores are summed in the original query-word order, name before text, exactly as before.

`Piece::check()` reads everything, including unused directory entries, checksums, ordering,
layout and exact field counts, and uses document-count bookkeeping. Every run read by a
query is checksummed in full, even if only part is used. Damage in bytes not read by a query
is found by a full check or the storage owner's checksums.

## Limits

Every value is caller-settable in `Limits`; defaults are guesses: piece bytes 16 GiB,
documents 10,000,000, distinct words 10,000,000, identity bytes 65,536, UTF-8 word bytes
65,536, words in either field of one document 10,000,000, I/O chunk bytes 65,536, returned
hits 10,000. Reads and writes are split at the I/O chunk size (zero is invalid), including
headers; tests use seven bytes. Every stored count or length is checked against the piece
range and the relevant limit before allocation. Document/count blocks contain at most 128 entries; positions are allocated only for one
document after the count, configured limit and encoded byte range have been checked. Overflow, out-of-range IDs, invalid UTF-8, bad checksums, inconsistent
lengths, trailing bytes and unsupported versions are errors. Input byte length is checked
before reading even the header. No clock, network or timing requirement is part of a check.
There is no format migration. A magic of `JSRWI` followed by another three-digit form
number returns `Error::AnotherForm`; engine reports it as `form`, CLI exit 1, before any
writer recovery. Invalid magic, truncation and corrupt contents remain `Error::Invalid`
(engine damage, exit 2).

Looking up other spellings of a typed word (`src/alternates.rs`) reads at most 320 dictionary
places and gives at most 8 answers, or 16 for words whose letters can carry reading marks (up to
3 marks a letter); past either it gives none. The values are guesses.

## Piece format, version 3

Version 3 has the bytes of version 2; only the words changed (tokenize README: Thai, Lao,
Khmer and Myanmar letters and marks are each a word), so a version 2 piece is of another form.

Fixed-width integers are unsigned little endian. Offsets are absolute, ends exclusive.
Every frame below ends with IEEE CRC32 (reflected polynomial 0xedb88320, initial
0xffffffff, final complement) over all its bytes except the CRC. The implementation uses a
256-entry table. An empty frame still has a CRC if specified below. Checksums detect
accidental damage, not a forged piece.

A variable integer is canonical unsigned base-128, least significant seven bits first;
bit 7 means another byte follows. It takes 1–5 bytes, with no redundant final zero group;
the fifth byte is at most 15. Zero is one zero byte.

The file is, in order:

1. Eight magic bytes, ASCII `JSRWI003`.
2. Identity records in increasing byte identity order: `identity_bytes:u32`, exactly that
   many identity bytes, `crc:u32`. Empty identities are allowed. Lengths are absent here.
3. Word records in increasing UTF-8 byte order, described below.
4. The field-length table: document order, runs of exactly 128 documents (last shorter).
   Each run is `name_length:u32, text_length:u32` per document, followed by `crc:u32`.
   There are no bytes for an empty table. Its size is `8*documents + 4*ceil(documents/128)`;
   its beginning is the document offset table's beginning minus that size.
5. The unchanged document offset table: one 20-byte frame per identity record,
   `start:u64, end:u64, crc:u32`.
6. The unchanged word offset table: the same slots, covering complete word records.
7. The unchanged 28-byte footer: `document_table_offset:u64, word_table_offset:u64,
   document_count:u32, word_count:u32, crc:u32`.

A word record contains:

1. A header frame: `word_bytes:u32`, that many nonempty UTF-8 bytes, `crc:u32`.
2. The name list, then the text list, each as described below. Either may be empty,
   but at least one must contain a document.
3. A single 60-byte descriptor frame: for the name list, then the text list,
   `document_count:u32, document_blocks_start:u64, position_blocks_start:u64,
   directory_start:u64`, followed by one `crc:u32` covering both descriptors.
   The name list ends where the text list starts; the text list ends at this frame.
   An empty list has equal start, position start, directory start and end offsets.

A field list contains `ceil(document_count/128)` blocks of each kind. All document blocks
come first, then all position blocks, then the directory. Block i covers documents
`128*i .. min(128*(i+1),document_count)` in that list, not in the piece:

- A document block frame contains, for each of its documents, `document_delta:varint,
  occurrence_count:varint`, followed by `crc:u32`. The first delta is the absolute document
  ID; subsequent deltas are from the preceding document **within this block**. IDs are
  strictly increasing throughout the list, below the piece's document count. Counts are
  positive and at most the configured field-word limit. Exactly 128 documents belong to
  every block except the last.
- A position block frame contains the corresponding documents' positions in document
  order, followed by `crc:u32`. The document block supplies each document's count; there
  are no counts here. For each document the first variable integer is its absolute first
  position, and the others are differences from the preceding position **of this document**.
  Zero differences retain repeated positions. Positions are nondecreasing u32 values;
  gaps and a first position of u32::MAX are valid.
- A directory entry is a 24-byte frame, one per block in block order:
  `last_document_id:u32, document_block_end:u64, position_block_end:u64, crc:u32`.
  Block starts are the corresponding preceding ends, or the descriptor's starts for block
  zero. Last IDs and both kinds of end increase strictly. The final document end equals
  the position start, and the final position end equals the directory start. Directories
  are read in windows of at most 32 entries, verifying every entry in the window.

Records and tables have no gaps or padding. The full check also requires each document's
summed occurrences over all words in each field to equal its single stored length.
Builders and mergers append sequentially without seeking. `tests/pieces.rs` independently
decodes this description and checks every CRC and every source occurrence for lists of
1, 127, 128 and 129 documents, empty fields, gaps and repeated positions.


## Word-form checks

`tests/word_form.rs` holds eleven contracts of the piece form; the fast check runs them all.
The existing `tests/pieces.rs` checks remain: their fixtures and combinations do not
subsume these contracts at the same strength.

| Tests | Retained size and assertion |
|---|---|
| w2a | 512 documents, 1 versus 50 occurrences of each of two words; non-phrase reads grow at most 10%. |
| w2b | 2,048 documents, four words, no marks; bytes read below piece length and overlapping bytes below 10% of reads. |
| w2c | 1,024 distinct scores, 1,000-byte identities, limit 1, best identity first; below 10% of piece bytes read. |
| w3 | 100,000 documents, eight common words, rare every 1,000th, limit 10; rare query reads below half common-only reads and agrees with exhaustive source-document BM25. |
| w4a (generated) | 1/127/128/129/270 documents, three pieces in both orders, marks/no marks, seven queries, limits 0/1/10/23/500, both caller tie orders; independent exhaustive identities and scores (absolute error below 1e-9), merged/fresh byte equality, merged answers. Includes more than ten ties, empty fields, gaps, duplicate positions and phrase/query repetitions. |
| w4a (phrase) | Four documents, limit 1; best scores fail the phrase, fields cannot bridge; exhaustive answer and exact winning identity. |
| w5 | Replacement across two pieces, single-piece rewrites with/without marks, vanished words, all-dead merge; fresh byte equality and exhaustive live ranking. |
| w6 (full damage) | Every truncation and all 255 alternative values at every byte of the two-document piece fail full check; XOR-1 damage at every byte never panics in search/merge. |
| w6 (I/O) | Partial read failure at every actual open/check/search/merge operation and partial write at every build/merge call; injected error identity propagates. |
| w6 (bounds) | Constant opening bytes at 1/129/2,048 documents with distinct terms; all seven caller limits reject build and open/full-check. |
| w6 (encountered damage) | XOR-1 at every byte for search with a phrase and merge; every changed byte actually read must yield an error, never panic; each sweep encounters damage. |
