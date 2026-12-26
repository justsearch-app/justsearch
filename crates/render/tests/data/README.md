`colors.pdf` is a hand-built PDF: one 72 by 144 point page, red top half, blue bottom half,
four objects, no fonts or images. It pins row order, the resolution default and the grey formula.

`cropped-rotated.pdf` adds a nonzero MediaBox origin, a smaller CropBox and a 90 degree turn.
`cycle.pdf` has a self-referencing page tree and no page. `sampling.pdf` stores a 10 by 10
bilevel stripe image in a 10 by 10 point rectangle on a 20 by 20 point page; `reduced.pdf`
stores 12 by 10 stripes in that rectangle. These pin raster bounds and small reductions.
