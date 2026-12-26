# Look

The picture model of JustSearch: EmbeddingGemma 2 (Google, 6 October 2026, Apache 2.0) in four-bit
numbers, 316 MB in five files whose sizes and SHA-256 stand in `FILES`. It gives a picture and a
question directions in one space of 256 numbers.

- `Runner` starts `jsr-embed look`, admits it only with this model and a known runtime, and asks
  for up to eight pictures (RGB, a million pixels at most) or questions at once. Only a whole
  answer to this very request with finite numbers of length one counts.
- `small` keeps a direction in 256 signed bytes, `alike` compares a question with a kept one.
- `MAKER` names the model and the steps around it. Directions of different makers are never
  compared; a new one lets every picture be looked at again.

The network's steps are in `embed` (`look.rs`), the program in `programs/jsr-embed`. Beside the
model's own reference in Python, questions agree to 1.0 and pictures to 0.994 or more.
