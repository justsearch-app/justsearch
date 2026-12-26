Benign generated fixtures for the evidence tests (2026-11-19; no privileged action or secret
in any of them). Keep them unchanged. SHA-256:

- `garden.pdf` 9adaa634d3ab59ba0330fec86e0b6a38a9aa161747f21747cea2df9724c49b4e: ten Courier
  lines on one page: visible, invisible render mode, off the page, white on white, purple on
  a purple rectangle, white on a black rectangle, in a disabled optional layer, a visible and
  an invisible address to an assistant, and a sentence that discusses instructions.
- `mixed.pdf` ba46eb49746762d289c6ae7063a7a15b5b3549a7a48371f056055a284b5acc4d: a native page,
  a scanned page, and the same scan with an invisible transcription over it.
- `orchard.png` c56789ec366be3f0961357b66d772c8b3353970868a1bfed50a349d615198560: two lines
  of text on a 960×640 picture.

`../../historical-index/` was made by the release program of 15b847a (before evidence) with
`jsr index <src> <index> --helpers 1` from `garden.pdf`, `orchard.png` and `unicode.txt`
(`Blüten und Äpfel.\n`), all with modification time 1,600,000,000 s; its recorded folder was
removed afterwards. Keep its bytes unchanged. One exception: when the stored words changed
(word-piece form 3), its word piece's magic was raised from `JSRWI002` to `JSRWI003` and the
store block checksum (SHA-256 of the piece content) written again; its documents hold no
Thai, Lao, Khmer or Myanmar letters, so its words are those form 3 stores. Likewise, when the
engine rows became form 6 (the unfinished carry-over row, which this index does not hold), its
`engine-form` row in `run-00000000000000000001-00000000000000000000` was raised from 5 to 6 and
that file's one block checksum (SHA-256 of the block's entries) written again.
