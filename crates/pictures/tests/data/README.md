Small fixtures created with Pillow, no external photographs or document content:
`color.png` and `color.tiff` are the same 2 by 3 RGB array, in row order:
red, green, blue, white, black, (80,130,210). `turned.jpeg` stores this array at quality 100,
no subsampling, and EXIF orientation 6 (90 degrees clockwise). `pages.tiff` adds a second
1 by 1 grey page, value 123. Tests pin the expected grey bytes independently of decoding.
`group3.tiff` is a 6 by 4 bilevel array, black where `(x+2*y)%3 == 0`, white elsewhere,
stored with CCITT Group 3 compression.
`gray16.png` and `gray16.tiff` store the unsigned 16-bit grey samples 0, 1, 255, 256 and 65535.
PNG is built directly from IHDR/IDAT/IEND chunks; TIFF uses Pillow's I;16 encoder. Pillow's
convert-to-L results are 0, 1, 255, 255, 255, distinguishing clamping from high-byte truncation.

Part 5c adds `palette.tiff`, `cmyk.tiff`, `alpha.tiff`, `float.tiff`, and their `.gray` oracles,
built with Pillow. Palette RGB entries: red, green, blue, (80,130,210). CMYK pixels:
(0,0,0,0), (40,80,120,30), (200,10,90,60), (255,255,255,255).
LA pixels: (0,255), (60,0), (128,90), (255,0). Float samples:
-10, 0, 0.4, 0.5, 1.5, 127.5, 254.6, 300. Oracles are Pillow convert("L") bytes.
Malformed EXIF cases are built around the stored JPEG in the test, retaining its pixel stream.

Ordinary WebP fixtures: `postcard.webp` is the same six colours as color.png,
saved lossless by Pillow; `turned-postcard.webp` adds standard EXIF orientation 6;
`lossy-postcard.webp` is the same colours at quality 87. The 3×3 changing
postcard alternates navy and yellow; decoration is a single translucent blue
dot. Neither represents one opaque static photograph.
