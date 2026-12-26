# embed

Produces token IDs and normalised vectors for B8 (`bekko-embedding-v1-a8m`).
`VERSION` is `1`, written as `embed=1` in the maker name (meaning design, point 2).

- `Tokenizer::from_reader` reads at most 33 MiB of JSON plus one byte to detect oversize.
  The ceiling rounds the model's 34,363,442-byte tokenizer up to a whole MiB. It checks
  B8's complete tokenizer structure and settings, including the normalizer,
  pre-tokenizer, post-processor, decoder, truncation, and padding. It checks the 249
  added entries and their flags, the 256,000-entry vocabulary, byte fallback, and
  the 580,604 ranked merge pairs. Malformed fields are named in errors. I/O errors,
  oversize and inconsistent encoding tables are reported separately. The caller
  checks the model identity and tokenizer fingerprint before loading.
- `Tokenizer::encode` takes at most 4,096 bytes of UTF-8 (meaning design, point 4).
  It reports invalid UTF-8 or excess length. It applies B8's space replacement,
  Metaspace splitting and ranked BPE with byte fallback. Literal added tokens go
  through these steps as ordinary text. BOS and EOS are inserted even for empty
  input. At most 512 IDs are returned, including both ends. The count includes both
  ends before truncation and is at most the input byte length plus three.
  Scratch memory is linear in the input byte length.
- `pool` takes one sequence of contiguous 384-component token rows and its 0/1
  attention mask (one entry per row, at most 512). It averages the selected rows
  in binary64 and normalises the mean to unit length, returning 384 binary32
  components (meaning design, point 2). It reports an invalid shape or mask,
  a mask selecting no tokens, or a mean of zero or nonfinite length.

The offline K2 example reads the tokenizer path as its first argument and
exchanges JSON lines on stdin and stdout through these same entry points.

```sh
cargo build --offline --release -p jsr-embed --example k2
target/release/examples/k2 /path/to/tokenizer.json
```

## Speech

`listen.rs` holds the steps around the speech model (crates/listen). `parts` cuts up to a minute
of sound into quarters of a minute, `waveform` gives a part the form the network takes, and
`Words` turns its answers, one token or none for every 80 ms, into words with their times. Those
of the picture model are in `look.rs`.
