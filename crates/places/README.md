# places

Which town a position is near, and the names people give that town. Second layer: no other
workspace part, no file access and no network. `nearest(north, east)` gives the number and
distance of the nearest of 172,401 settlements, within 60 km. `places(numbers)` gives their
names as they are compared (`key`: capitals, no accents, "ß" as "SS"; umlauts also written out,
"MUENCHEN"): the town's own, its larger city's (Linden is in Hannover), and those of its region,
country and the islands, lakes, seas and mountains it lies at (Westerland: Sylt, Nordsee).

Reading a photo needs only the positions; the names are unpacked in the search, and only the
blocks that hold the towns of the person's own photos.

## The data

`data/points.bin` (2.1 MB) and `data/names.bin` (2.3 MB) are built by

    python3 tools/places_pack.py <source folder> crates/places/data

which describes the sources and both forms, and works out offline which area holds which town.
Built on 22 December 2026; the same sources give the same bytes.

- [GeoNames](https://www.geonames.org): settlements over 1,000 people or seats of an
  administration, their names in other languages, regions and countries.
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); shortened and joined here.
- [Unicode CLDR](https://cldr.unicode.org): country names in eight languages. Unicode licence.
- [Natural Earth](https://www.naturalearthdata.com) 1:10m: outlines of lakes, seas, islands and
  mountains, used only to decide which towns lie at them. Public domain.

Names are in English, German, the languages of the country and, for towns over 40,000 people,
French, Spanish, Italian, Dutch, Portuguese and Polish. The name shown is the one GeoNames
gives, English for the best-known cities. A quarter of a city shows the city's name.
