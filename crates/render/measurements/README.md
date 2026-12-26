# Part 5a figures and the part 5c amendment

The agreed part 5c contract accepts the two colour pages no worse than their recorded
mean absolute grey differences (plus 0.5). They no longer block part 5a on colour accuracy:

| Page | Recorded difference from Poppler |
|---|---:|
| govdocs1/000163.pdf, page 1, JPEG ICC | 9.030128936423054 |
| napierone/0030-pdf.pdf, page 1, JPEG 2000 ICC | 10.99906649322825 |

118 of the 120 accessible scanned pages met the original difference limit of 8; all selected
sizes agreed within one pixel. OHR-Bench coverage remains unverified because it is withheld.
No stronger colour compatibility is promised. The new gate preserves these two recorded
results; it does not change their pixels.

The pages come from public document collections that are not in this repository, and the raw
logs are not kept here either.

| Default 50,000,000-pixel page | Peak RSS KiB | Wall seconds | Start load (1/5/15 min) |
|---|---:|---:|---|
| render, original run | 250064 | 0.264879 | 27.105 / 24.918 / 19.464 |
| pictures, original run | 100472 | 0.143480 | 27.105 / 24.918 / 19.464 |
| render, allocation repair | 250044 | 0.209 | 7.555 / 9.253 / 11.930 |
| pictures, allocation repair | 100520 | 0.098 | 7.555 / 9.253 / 11.930 |

RSS was measured with GNU time on the short synthetic byte-adapter input. These are observations,
not bounds on intermediates. The original run's slowest page was `0029-pdf.pdf`, page 1:
0.389687 s wall (0.37 s GNU time), load 24.837 / 17.332 / 15.892; maximum observed page RSS
was 252752 KiB. Time varies with machine load; no speed comparison is inferred.

The original standalone graphs added 76 external libraries for render and 24 for pictures.
These historical figures predate linking the drawing helper into jsr.

The allocation repair passed the executable P5a-1/3/4/5 and N1/2/3/4 checks. It retained the
same two colour differences. Its nine new refusal regressions failed before and passed after.
Outside a helper the renderer still
has unbounded intermediate allocations and execution time. Part 5c connects decoding only
inside a helper with allocator and per-page time bounds.
