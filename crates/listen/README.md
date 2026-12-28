# Listen

Recordings found by what was said in them. This part turns a file into minutes of sound, picks
the minutes to hear, asks the model program for the words and says which of them to believe. It
reads no index and no record; the engine's stage (`Listening` in its README) does that.

The model is Granite Speech 5.0 470M TurboCTC (IBM, Apache 2.0) in eight-bit numbers, 554 MB in
two files whose sizes and SHA-256 stand in `FILES`. It writes down what it hears in several
languages, German and English among them, with the time of each word.

- `is_sound` knows a recording by its name: aac, aif, aiff, amr, flac, m4a, m4b, mp3, oga, ogg,
  opus, wav, wma. The sound of films is left out for now.
- `Sound` gives one minute at a time, as 16,000 samples a second, from the bounded helper
  `jsr helper sound minute=<n> ms=<n>`. Plain WAV files are read by our own small reader (`wav`:
  whole numbers of 8 to 32 bits and 32 and 64-bit fractions, any rate, channels averaged); MP3,
  AAC, M4A with AAC or ALAC, Ogg with Vorbis or Opus, FLAC, AIFF and coded WAV by `packed` with
  the Rust decoders symphonia and symphonia-opus. The file is walked from its start for every
  minute, which is placed by the times of its packets: the library's jumps and a file's own word on
  its length ended some recordings early.
- What the helper cannot decode (WMA, AMR, Speex, GSM, some kinds of AAC), finds damaged or gives only in
  part (the plain core of HE-AAC) goes to `/usr/bin/ffmpeg`, shut in like the decoder of HEIC
  photos (crates/sys `sealed`): no network, no files of the person, bounded memory and time, the
  recording as a write-protected copy in memory. Only sound formats are allowed, no lists of other
  files. Without `ffmpeg` or `bwrap`, and on Windows and macOS, the part stands, damaged ones are
  settled, and other codings (`Piece::Unknown`) are found by their names, tried again in a later
  run and not counted as waiting; WMA and AMR are not even opened there (`is_beyond`).
  Files over 512 MiB other than WAV stay names too.
- `next_minute`: up to 5 minutes are heard whole. Of longer recordings the first minute and then
  one in five, at least 5 and at most 24, which is one of two hours. What was said in the other
  minutes is not found.
- `silent` minutes never reach the model, which made "C. C." of one. `said` believes a minute only
  with three different words of two letters: applause and closing music gave "Il." or "Okay.".
- `Runner` starts `jsr-embed listen`, admits it only with this model and a known runtime, and
  asks for one minute at once. Only a whole answer to this very request counts, with rising times
  inside the minute, from a program that still answers afterwards.
- `MAKER` names the model and the steps around it; with a new one every recording is heard again.

Beside the model's reference in Python 7 of 7 pieces gave the same words and times. On one
efficiency core at 3.8 GHz a minute takes 10 to 11 seconds, so an hour-long talk (12 minutes
heard) about two minutes. The program holds 1.3 GB, for a moment 1.9 GB while it loads.

`src/tone.opus` is three seconds of a made tone.
