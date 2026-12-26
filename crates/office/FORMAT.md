# Contract F oracle

Written before the baseline build. All expected strings are literal, independent of the reader.

| ID | Stored | Format | Expected | 1904 | Type |
|---|---|---|---|---|---|
| general-zero | 0 | General | 0 | False | n |
| general-minus-zero | -0 | General | 0 | False | n |
| general-plain-small | 0.000000001 | General | 0.000000001 | False | n |
| general-scientific-small | 0.00000000015 | General | 1.5E-10 | False | n |
| general-scientific-negative | -0.00000000015 | General | -1.5E-10 | False | n |
| general-plain-large | 99999999999 | General | 99999999999 | False | n |
| general-scientific-large | 100000000000 | General | 1E+11 | False | n |
| general-scientific-six | 123456789012 | General | 1.23457E+11 | False | n |
| general-eleven-digits | 1.23456789012 | General | 1.2345678901 | False | n |
| general-half-positive | 123456789.125 | General | 123456789.13 | False | n |
| general-half-negative | -123456789.125 | General | -123456789.13 | False | n |
| general-strip-zero | 12.5000 | General | 12.5 | False | n |
| general-negative | -12.5 | General | -12.5 | False | n |
| zero-placeholder | 0 | 0.00 | 0.00 | False | n |
| optional-placeholder | 12.5 | 0.## | 12.5 | False | n |
| optional-zero | 0 | # |  | False | n |
| padding | 7 | 0000 | 0007 | False | n |
| fixed-round | 1.375 | 0.00 | 1.38 | False | n |
| fixed-negative | -1.375 | 0.00 | -1.38 | False | n |
| thousands | 1234567.5 | #,##0.00 | 1,234,567.50 | False | n |
| percent | 0.125 | 0.0% | 12.5% | False | n |
| percent-twice | 0.125 | 0.0%% | 1250.0%% | False | n |
| exp-positive | 12345 | 0.00E+00 | 1.23E+04 | False | n |
| exp-negative | 0.00123 | 0.00E+00 | 1.23E-03 | False | n |
| exp-minus | 12345 | 0.00E-00 | 1.23E04 | False | n |
| exp-minus-small | 0.00123 | 0.00E-00 | 1.23E-03 | False | n |
| quoted | 4 | 0" units" | 4 units | False | n |
| escaped | 4 | 0\q | 4q | False | n |
| underscore | 4 | 0_x | 4  | False | n |
| fill | 4 | 0*x | 4 | False | n |
| general-in-section | 1.25 | "N="General | N=1.25 | False | n |
| colour | 2 | [Red]0 | 2 | False | n |
| locale | 2 | [$-409]0 | 2 | False | n |
| currency | 2 | [$€-407]0 | €2 | False | n |
| one-negative | -4 | 0 | -4 | False | n |
| two-positive | 4 | 0;(0) | 4 | False | n |
| two-zero | 0 | 0;(0) | 0 | False | n |
| two-negative | -4 | 0;(0) | (4) | False | n |
| three-positive | 4 | 0;(0);"zero" | 4 | False | n |
| three-negative | -4 | 0;(0);"zero" | (4) | False | n |
| three-zero | 0 | 0;(0);"zero" | zero | False | n |
| four-positive | 4 | 0;(0);"zero";"T="@ | 4 | False | n |
| four-negative | -4 | 0;(0);"zero";"T="@ | (4) | False | n |
| four-zero | 0 | 0;(0);"zero";"T="@ | zero | False | n |
| condition-fallback | 101 | [>100]0.00 | 101 | False | n |
| fraction-fallback | 1.25 | # ?/? | 1.25 | False | n |
| scaling-fallback | 1234 | 0, | 1234 | False | n |
| unknown-token | 12.5 | 0Q | 12.5 | False | n |
| unsupported-bracket | 12.5 | [DBNum1]0 | 12.5 | False | n |
| literal-36 | 4 | 0$ | 4$ | False | n |
| literal-45 | 4 | 0- | 4- | False | n |
| literal-43 | 4 | 0+ | 4+ | False | n |
| literal-47 | 4 | 0/ | 4/ | False | n |
| literal-40 | 4 | 0( | 4( | False | n |
| literal-41 | 4 | 0) | 4) | False | n |
| literal-58 | 4 | 0: | 4: | False | n |
| literal-33 | 4 | 0! | 4! | False | n |
| literal-94 | 4 | 0^ | 4^ | False | n |
| literal-38 | 4 | 0& | 4& | False | n |
| literal-39 | 4 | 0' | 4' | False | n |
| literal-126 | 4 | 0~ | 4~ | False | n |
| literal-123 | 4 | 0{ | 4{ | False | n |
| literal-125 | 4 | 0} | 4} | False | n |
| literal-60 | 4 | 0< | 4< | False | n |
| literal-62 | 4 | 0> | 4> | False | n |
| literal-61 | 4 | 0= | 4= | False | n |
| literal-space | 4 | 0  | 4  | False | n |
| text-section | hello | 0;(0);"zero";"T="@ | T=hello | False | s |
| text-one | hello | 0 | hello | False | s |
| text-two | hello | 0;(0) | hello | False | s |
| text-three | hello | 0;(0);"zero" | hello | False | s |
| date-y | 36526 | y | 2000 | False | n |
| date-yy | 36526 | yy | 00 | False | n |
| date-yyyy | 36526 | yyyy | 2000 | False | n |
| date-m | 36526 | m | 1 | False | n |
| date-mm | 36526 | mm | 01 | False | n |
| date-mmm | 36526 | mmm | Jan | False | n |
| date-mmmm | 36526 | mmmm | January | False | n |
| date-mmmmm | 36526 | mmmmm | J | False | n |
| date-d | 36526 | d | 1 | False | n |
| date-dd | 36526 | dd | 01 | False | n |
| date-ddd | 36526 | ddd | Sat | False | n |
| date-dddd | 36526 | dddd | Saturday | False | n |
| date-zero | 0 | yyyy-mm-dd | 1900-01-00 | False | n |
| date-one | 1 | yyyy-mm-dd | 1900-01-01 | False | n |
| date-pre-leap | 59 | yyyy-mm-dd | 1900-02-28 | False | n |
| date-fake-leap | 60 | yyyy-mm-dd | 1900-02-29 | False | n |
| date-post-leap | 61 | yyyy-mm-dd | 1900-03-01 | False | n |
| date-last-date | 2958465 | yyyy-mm-dd | 9999-12-31 | False | n |
| date-negative-fallback | -1 | yyyy-mm-dd | -1 | False | n |
| date-upper-fallback | 2958466 | yyyy-mm-dd | 2958466 | False | n |
| date-h | 0.5 | h | 12 | False | n |
| date-hh | 0.125 | hh | 03 | False | n |
| date-minutes-after | 0.53125 | h:mm | 12:45 | False | n |
| date-minutes-before | 0.03125 | mm:ss | 45:00 | False | n |
| date-seconds | 0.5 | s | 0 | False | n |
| date-seconds-two | 0.5 | ss | 00 | False | n |
| date-tenth | 1e-06 | ss.0 | 00.1 | False | n |
| date-hundredth | 1e-06 | ss.00 | 00.09 | False | n |
| date-millisecond | 1e-06 | ss.000 | 00.086 | False | n |
| date-am | 0.125 | h AM/PM | 3 AM | False | n |
| date-pm | 0.5 | h AM/PM | 12 PM | False | n |
| date-ap | 0.5 | h A/P | 12 P | False | n |
| date-elapsed-hours | 1.5 | [h] | 36 | False | n |
| date-elapsed-minutes | 1.5 | [m] | 2160 | False | n |
| date-elapsed-seconds | 1.5 | [s] | 129600 | False | n |
| date-round-minute | 0.999999 | hh:mm | 00:00 | False | n |
| date-round-second | 0.999999 | hh:mm:ss | 00:00:00 | False | n |
| date-round-date | 36526.999999 | yyyy-mm-dd hh:mm:ss | 2000-01-02 00:00:00 | False | n |
| date-date-far-out | 1e100 | yyyy-mm-dd | 1E+100 | False | n |
| epoch-1904-zero | 0 | yyyy-mm-dd | 1904-01-01 | True | n |
| epoch-1904-sixty | 60 | yyyy-mm-dd | 1904-03-01 | True | n |
| builtin-0 | 1.25 | 0 | 1.25 | False | n |
| builtin-1 | 1.5 | 1 | 2 | False | n |
| builtin-2 | 1.375 | 2 | 1.38 | False | n |
| builtin-3 | 1234 | 3 | 1,234 | False | n |
| builtin-4 | 1234.5 | 4 | 1,234.50 | False | n |
| builtin-9 | 0.125 | 9 | 13% | False | n |
| builtin-10 | 0.125 | 10 | 12.50% | False | n |
| builtin-11 | 12345 | 11 | 1.23E+04 | False | n |
| builtin-14 | 36526 | 14 | 2000-01-01 | False | n |
| builtin-15 | 36526 | 15 | 1-Jan-00 | False | n |
| builtin-16 | 36526 | 16 | 1-Jan | False | n |
| builtin-17 | 36526 | 17 | Jan-00 | False | n |
| builtin-18 | 0.5 | 18 | 12:00 | False | n |
| builtin-19 | 0.5 | 19 | 12:00:00 | False | n |
| builtin-20 | 0.5 | 20 | 12:00 | False | n |
| builtin-21 | 0.5 | 21 | 12:00:00 | False | n |
| builtin-22 | 36526.5 | 22 | 2000-01-01 12:00 | False | n |
| builtin-49 | 12.5 | 49 | 12.5 | False | n |
| iso-general | 2000-01-01T12:00:00Z | General | 2000-01-01T12:00:00Z | False | d |
| iso-date | 2000-01-01T12:00:00Z | yyyy-mm-dd hh:mm:ss | 2000-01-01 12:00:00 | False | d |

Open cases (not asserted):

- date-zero: F includes serial 0 but does not define its calendar spelling. Excel convention 1900-01-00 is provisional, excluded.
- date-y: F lists y but does not explicitly fix single-y width. 2000 is provisional, excluded.
- optional-zero: F lists # but does not explicitly say whether a zero with only optional placeholders is empty; provisional, excluded.

Untested: dates beyond year 9999 in the 1904 epoch; arbitrary-precision interpretation of very long decimal inputs; locale built-in IDs not enumerated by F.

## Round 2 amendments (before implementation)

`?` pads missing leading/trailing zero digits with spaces; unsupported sections do not affect the selected section. Only an unescaped, unquoted slash between digit placeholders is a fraction. Built-in 37 and 38 retain the space in the positive section.

| ID | Stored | Format | Expected |
|---|---|---|---|
| question-padding | 7 | `???` | `  7` |
| question-zero | 0 | `?` | ` ` |
| question-decimal | 12.5 | `0.???` | `12.5  ` |
| question-round | 1.375 | `0.??` | `1.38` |
| fraction-zero | 1.25 | `0/0` | `1.25` |
| fraction-hash | 1.25 | `#/#` | `1.25` |
| literal-quoted-slash | 4 | `0"/"0` | `0/4` |
| literal-escaped-slash | 4 | `0\/0` | `0/4` |
| section-unused-condition | 1234 | `#,##0;[>100]0` | `1,234` |
| section-unused-fraction | 1234 | `#,##0;# ?/?` | `1,234` |
| section-unused-scaling | -1234 | `0,;(#,##0)` | `(1,234)` |
| section-unused-token | 0 | `0Q;0;"zero"` | `zero` |
| accounting | 256447 | `_-* #,##0_-;\-* #,##0_-;_-* "-"??_-;_-@_-` | ` 256,447 ` |
| accounting-zero | 0 | `_-* #,##0_-;\-* #,##0_-;_-* "-"??_-;_-@_-` | ` -   ` |
| builtin-37-positive | 1234 | `37` | `1,234 ` |
| builtin-37-negative | -1234 | `37` | `(1,234)` |
| builtin-38 | 1234 | `38` | `1,234 ` |
| builtin-39 | -1234.5 | `39` | `(1,234.50)` |
| builtin-40 | 1234.5 | `40` | `1,234.50` |
| builtin-48 | 12345 | `48` | `12.3E+3` |
| builtin-12 | 1.25 | `12` | `1.25` |
| builtin-13 | 1.25 | `13` | `1.25` |
| builtin-unknown | 1.25 | `163` | `1.25` |

The amendment maps only the enumerated built-in IDs; unlisted IDs (including 14–22 and 45–47) now use General. The earlier provisional built-in date rows above are updated accordingly.

## Binary Office 97–2003

The `doc 1`, `xls 1` and `ppt 1` makers use the compound-file directory to open root
streams on demand. The CFB bounds are 100,000 directory entries and a total walk
budget of four times the physical sector count (mini-sectors charged by their
size), under each maker's `*-cfb-entries` and `*-cfb-sectors`. Title and author come
from SummaryInformation. The title appears first and the author is a field.

- Word follows the selected table stream and its piece table. It emits the body,
  footnotes, endnotes, distinct header and footer stories, comments and main text
  boxes in that order. Main text boxes follow the body. Tracked deletions may
  appear and header text boxes are outside this reader. Its bounds are
  `doc-pieces=1000000` and `doc-runs=10000000`.
- Excel follows workbook sheet order, including hidden worksheets, formats stored
  cell values, and reads notes, headers, footers and text boxes. Its bounds are
  `xls-strings=1000000` and `xls-records=10000000`.
- PowerPoint follows the live edit's persist directory, with older saves supplying
  unchanged objects. Page marks follow the live list, including hidden and empty
  slides. Slide drawings are followed by their notes. Comments, masters, layouts
  and handouts are outside this reader. Its bounds are `ppt-records=10000000`,
  `ppt-depth=64`, `ppt-edits=10000`, `ppt-persist=1000000` and `ppt-slides=100000`.

Fields and formulas contribute their cached results. External links, embedded
OLE objects and pictures are outside these readers. Word before 97, Excel BIFF5/7
and encrypted inputs fail with a diagnostic. Disguised RTF, HTML and ZIP packages
fail with a content diagnostic.
