# Second word-form fixture

`second-form-index/` was made by a release build of main `782fdf5d` (word-piece form 2, the
last form with Thai, Lao, Khmer and Myanmar letters in runs) on 2026-12-05 with
`jsr index <docs> <index> --helpers 1`. Its files, without trailing spaces:
`thai.txt` holding `ประกาศกรมพัฒนาพลังงานทดแทนและอนุรักษ์พลังงาน` and `ພາສາລາວ` on two lines,
and `latin.txt` holding `renewable energy and conservation`, each line ending in a newline
(`UPGRADE_FILES` in `unspaced.rs`). The recorded source folder was removed afterwards. It has
store form 2, engine row form 5 and word-piece form 2. Keep its bytes unchanged.
