`scan-memory.png` is a generated 1024×1024 all-white, eight-bit grey PNG. Its
compressed source fits a small helper bound while a decoded page buffer does
not. The real drawing-helper test checks a death at 512 KiB and pixels at 8 MiB;
no image-generation library is needed to run the test.

`second-look.png` (600×300 grey) holds the words "copper", "spindle" and "linen" at the left
and "48 73" at the right; `second-look-read.png` is the same without "48 73". Both were drawn
with Pillow in DejaVu Sans 28 px. second_look.rs reads them with a stand-in Tesseract that
answers the first look with the three words only.
`second-look-boxes.png` is `second-look-read.png` with three empty boxes to tick at the right.

`red-blue-green.mp4` was made with ffmpeg from its own test sources: 128×64, H.264 and AAC, a second of red
beside blue without a sound, then a second of green with a tone, marked as lying on its side.
playing.rs plays it.
`red-blue-green-in-pieces.mp4` is the same film written in pieces of 0.4 seconds, as some recorders do
(`-c copy -movflags frag_keyframe -frag_duration 400000`): its head knows only the first of them.
