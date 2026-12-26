# recognize

One grey page (width, height, one byte per pixel) and three or four loaded networks in; lines with text,
four pixel corners and confidence in reading order out. `GrayPage::new` validates the buffer
before any indexing. `read_page` uses PP-OCRv6 small's detector, the text-line orientation
classifier and its CTC reader. It holds no files or lasting state and names no executor type.
`Network::run` exchanges checked, contiguous, finite `f32` arrays; the owner supplies each
implementation. Replacing the executor does not change the image-processing API.

The pipeline follows PaddleOCR 3.7.0/PaddleX 3.7.2's general OCR settings: minimum detector side
64, maximum 4000 rounded to multiples of 32, segmentation .3, mean box score .6, expansion 1.5,
at most 3000 contours, six crops per recognition batch, 48-pixel reader height, padded minimum
width 320 and maximum 3200. Grey channels are replicated into three channels. It finds rotated
minimum rectangles, expands and orders them, cuts with cubic interpolation, turns tall cuts
90 degrees, classifies their 180-degree orientation, then decodes the reader's CTC probabilities.
Corners keep the page's orientation.

Further readers know scripts the first one does not (`Second`, `Script`): Cyrillic (Metrika Labs)
and Korean (Beeam9), each trained from the same small reader. They see only lines the first reader
leaves in doubt: confidence below .95, far fewer letters than the line has room for, or only letters
whose shapes Cyrillic has too. A line one of them reads surely in its own script is not shown to the
next, and the script last read surely is asked first. The 24 longest lines come first, then others
from all over the page. A reader that finds no word of its script in 60 lines (more than a page of
ordinary print has) is not asked again on that page: the owner's limit of time holds for a worn page
of 600 doubtful lines too, where a few lines in another script can be missed. They try a line both
ways up, because the orientation classifier takes many upright lines of these scripts for turned
ones, with half a line's length of room behind them as they were trained.

Their answer counts when it is surer than the first, or mostly in their script and much fuller, and
the page proves to have the script: a line of eight Cyrillic letters read at .9 or four Korean
syllables at .95, or the word itself with four or two. The first reader knows Chinese and Japanese,
which the Korean one turns into syllables: a line in which the first saw such letters proves no
Korean. For Cyrillic it needs a letter whose shape no Latin one has: worn capitals such as "MAX
TEMP" are read as Cyrillic just as surely, so shared shapes prove nothing. A quarter of letters in
the script is enough for a line in two languages.

Limits: neither further reader knows the other's script, so a line in both keeps its Cyrillic and
mostly loses its Korean, as Korean beside Chinese or Japanese in one line does; on lines of their
own both are read. On a page that has Cyrillic a Latin word made only of shared shapes ("TOP") can
become Cyrillic; on one that has none a Cyrillic word without a letter of its own shape ("МОСКВА",
"УНИВЕРСИТЕТ") stays Latin.

Measured on 25 December 2026, share of a page's words found by the first reader alone and with the
further ones: printed Russian pages .03 and .93 (clean), .98 (damaged; the misses are lines the
detector does not find); MDPBench's Russian scans .02 and .88 (8 pages), photos .03 and .56 (4, one
handwritten); its Korean scans .11 and .89 (10), photos .64 (5). A page in these scripts takes about
half as much time again, a worn one in other scripts up to that. No line changed of 7,449 on 60
English and German scans and photos, of 1,152 short lines of worn capitals or of 2,725 in seven
other languages; one of 3,069 in Chinese and Japanese, misread before too.

Lines are ordered top to bottom, then left to right within 10 pixels, as Paddle does; this is not
a general document-layout reading order.

`Dictionary::from_inference_yml` accepts the `PostProcess.character_dict` block sequence of
scalar strings exported in the model's inference.yml, with YAML single/double quotes and Unicode
escapes; it prepends the blank token and appends space as Paddle does. Unsupported YAML syntax
is an error. The owner reads that file; this part accepts its UTF-8 text. No embedded dictionary.

Bounds: 50,000,000 page pixels (agreed scans ceiling), 4000 maximum detector side (Paddle setting),
64,000,000 values per exchanged array (guess allowing the detector's 48M input values and batched
reader outputs), eight array dimensions (guess), 10,000,000 dictionary bytes, 100,000 labels and
64 UTF-8 bytes per label (guesses above this model's vocabulary). The detector bounds contours;
only six full-resolution line crops are retained at once. Empty pages return no lines. Bad
buffers, oversized pages/crops, malformed dictionaries, invalid network shapes/nonfinite values
and network errors return errors, without a panic boundary here. The caller owns a process
deadline; there is no clock, process owner or network access in this part.

Limits: grey pages only, the three named model architectures and fixed general OCR settings.
No document orientation classifier, PDF rendering, picture-file decoding, handwriting promise,
layout inference, or accelerator. Inputs above a bound are refused, never silently truncated.
Floating-point geometry and native kernels can differ slightly from Paddle's OpenCV/Paddle
implementation; the reference suite reports text/corner differences and judges word recall.
The pipeline algorithms were ported from the Apache-2.0 PaddleX processors (see the repository's
external scans references); this implementation uses no OpenCV or polygon dependency.
