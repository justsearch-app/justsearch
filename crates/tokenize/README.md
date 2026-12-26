# tokenize

Splits text into the words the index stores and the search looks up.

- In: a `&str`.
- Out: words in order, each lower-cased (Unicode `to_lowercase`) after NFKC normalisation, with
  its position (0, 1, 2, ...).
- A word is a run of letters, marks and digits (`char::is_alphanumeric`, plus combining marks
  inside a word). Every other character separates words. Han, Hiragana and Katakana characters
  are each a word of one character (no dictionary). So is every letter and mark (general
  category L* or M*) of the scripts written without spaces between words: Thai and Lao
  (U+0E00-0EFF), Myanmar (U+1000-109F, U+A9E0-A9FF, U+AA60-AA7F) and Khmer (U+1780-17FF,
  U+19E0-19FF), after NFKC (Thai SARA AM is two words, NIKHAHIT and SARA AA). Their digits
  are not: they join runs as other digits do. A mark of another script after such a letter
  separates, as after Han. Khmer and Myanmar marks written in different but equivalent
  orders stay different words (NFKC does not unify them).
- `for_each_joined` also says, for each word, whether it is such a letter or mark and whether
  the character before it (after NFKC) was one too. Search makes a phrase of each unquoted
  run of two or more (engine README).
- `count_in_runs` counts words as the earlier rule (word-piece form 2) did, with those
  scripts' letters and marks in runs like other letters. Page and evidence word counts use it,
  so which pages are recognized and what a reading records stay as they were.
- `unpointed` gives a search the other spellings of an Arabic, Persian or Hebrew word: without the
  marks that only say how it is read (U+064B-0652, U+0670, the Hebrew points) and with the Arabic
  or Persian kaf and yeh for each other. Words are stored as written, so no index is made anew.
  Hamza, madda and teh marbuta are letters and stay.
- Limits: a word longer than 64 characters is dropped (not cut), so run-together garbage does not
  fill the dictionary; it still takes a position. Letters of the scripts above are never dropped
  this way, as each is a word.
- Errors: none; any `&str` is accepted.
- Search uses the same words and positions for queries and for citing matches in served text.
  `for_each_spanned` also reports the original UTF-8 byte range of each word. A single
  character can produce multiple normalized words with overlapping ranges.
  The ranking oracle (tools/oracle.py) reads the stored words through `jsr dump`.
- `for_each_between` and `for_each_spanned_between` leave one position unused at each given
  byte offset, so no phrase spans it (the messages of a mailbox, crates/engine `messages.rs`).
  Without breaks they equal `for_each` and `for_each_spanned`.
