#!/bin/sh
# The desktop needs no Node at runtime. Test copies only; never change a source file.
set -eu
d=crates/jsr/src/bin/letter/checks
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT HUP INT TERM
# Each fault runs its whole test file. Up to six do so at a time; on a busy computer a test that watches the time can
# miss its fault. So what was missed runs once more alone, and that decides.
jobs=$(nproc); [ "$jobs" -le 6 ] || jobs=6
side_by_side(){
 cat >"$logs/cases"; : >"$logs/missed"
 xargs -r -d '\n' -P "$jobs" -I '{}' sh -c 'sh "$1/plant.sh" "$2" "$3" "$4/run.$$" "$5" || printf "%s\n" "$5" >>"$4/missed"' - "$d" "$1" "$2" "$logs" '{}' <"$logs/cases"
 while read -r line; do
  sh "$d/plant.sh" "$1" "$2" "$logs/alone" "$line" </dev/null || { cat "$logs/alone"; echo "UI plant missed its own test: ${line%% *}"; exit 1; }
  echo "${line%% *}: missed beside the others, caught alone"
 done <"$logs/missed"
}
if command -v node > /dev/null 2>&1; then
 for fault in clue-tags-hidden clue-clear-ignored; do
  if TZ=Europe/Berlin JSR_CLUE_PLANT=$fault node --test --test-reporter=tap "$d/clues.cjs" >"$logs/$fault" 2>&1 || ! grep -Eq '^not ok [0-9]+ - visible active chips reflect real independent choices and Clear all clears them' "$logs/$fault"; then
   cat "$logs/$fault"; echo "UI plant missed its own test: $fault"; exit 1
  fi
  echo "$fault: visible active chips and Clear all failed as planted"
 done
 if TZ=Europe/Berlin JSR_CLUE_PLANT=filter-stays-on node --test --test-reporter=tap "$d/clues.cjs" >"$logs/f" 2>&1 || ! grep -Eq '^not ok [0-9]+ - what hides files is named' "$logs/f" || [ "$(grep -c '^not ok ' "$logs/f")" -ne 1 ]; then
  cat "$logs/f"; echo "UI plant missed its own test: filter-stays-on"; exit 1
 fi
 echo "filter-stays-on: what hides files failed as planted"
 side_by_side JSR_CLUE_PLANT clues.cjs <<'CASES'
typed-day-waits a typed day takes effect
typed-half-a-year a typed day takes effect
clue-yesterday-is-today since yesterday begins at the midnight
clue-space-of-before only the Space in front is searched
clue-space-unsaid only the Space in front is searched
clue-space-opens-the-results only the Space in front is searched
filter-day-unexplained what hides files is named
empty-dates-blamed what hides files is named
CASES
 side_by_side JSR_PLAY_PLANT play.cjs <<'CASES'
card-plays-from-its-beginning a card plays by the hand
card-forgets-its-place a card plays by the hand
card-recording-forgets-its-place a recording whose words were read goes on
card-beside-another one card has the player at a time
card-pushes-the-pens one card has the player at a time
card-leaves-its-place-behind a video that plays on its card goes on
card-handed-to-another-file a video that plays on its card goes on
card-stops-when-opened a video that plays on its card goes on
card-recording-stops-when-opened a recording that plays on its card goes on
card-recording-begins-elsewhere a recording that plays on its card goes on
card-heard-under-a-file a card under a file that covers it
card-begins-again-under-a-file of two that lie over each other
pictures-as-large-as-there-are its pictures are made as large as they are seen
pictures-stay-small its pictures are made as large as they are seen
pictures-anew-for-nothing its pictures are made as large as they are seen
pictures-anew-while-it-grows its pictures are made as large as they are seen
larger-pictures-break-the-sound its pictures are made as large as they are seen
larger-pictures-from-elsewhere its pictures are made as large as they are seen
paused-picture-stays-small its pictures are made as large as they are seen
card-says-nothing-of-it a file that cannot be played on its card
card-sound-awake-for-nothing a file that cannot be played on its card
card-moment-is-a-left-place a video is come back to where it was left
place-lost-on-return a recording is come back to where it was left
film-place-lost-on-return a video is come back to where it was left
left-film-place-before-the-found-one a video is come back to where it was left
one-behind-plays of two that lie over each other
one-behind-is-marked of two that lie over each other
left-place-before-the-found-one a recording is come back to where it was left
last-sentence-stays-marked the sentence that is heard stands out
last-played-forgotten a key pressed where nothing is typed
plays-by-itself an opened video stands at the place that was found
found-place-unused an opened video stands at the place that was found
kept-place-unused it opens where it stood before
two-play one plays at a time
picture-by-its-own-clock the pictures follow the sound
reads-all-at-once it asks a little ahead only
stops-out-of-sight it asks a little ahead only
old-run-heard what still comes of an earlier place is not played
old-run-heard-after-the-wait its pictures are made as large as they are seen
plays-beside-its-program what is opened in its own program
sound-stays-awake one plays at a time
pause-forgets-the-place paused it stands where it was heard
silent-without-sound a computer without sound still shows its videos
end-has-no-return at its end it stands still
unknown-end-has-no-return a film whose length nobody knows
nothing-to-go-on-from a film whose length nobody knows
button-plays-twice the keys play
field-loses-its-keys the keys play
closed-plays-on closed or put away it is silent
pens-over-another-player what lies over the files knows whether the line of a player is there
starts-within-the-sentence a found word is heard with its sentence
minute-name-is-a-place a found word is heard with its sentence
click-from-the-word a press on a sentence plays it
choosing-words-plays a press on a sentence plays it
found-word-loses-its-colour the sentence that is heard stands out
next-match-unheard a found word is heard with its sentence
CASES
 side_by_side JSR_LETTER_PLANT collect.cjs <<'CASES'
collect-name-stays adding and removing names
collect-late-names a late answer
collect-make-early make Space waits
collect-chosen-lost make Space waits
collect-typed-lost a name typed without Enter
collect-too-soon collect waits
collect-escape-lost the first choice
collect-doubles a line proves
collect-whole-year over two hundred
collect-silent-double an existing Space
collect-stays-behind making a Space
CASES
 side_by_side JSR_LETTER_PLANT guide.cjs <<'CASES'
guide-start-page-flashes the first start shows neither
guide-back-to-nothing the first start shows neither
guide-searches-everything in the guide only its files are searched
guide-words-taken-along in the guide only its files are searched
guide-takes-own-cards no card can be moved into the guide
guide-keeps-the-open-file a file that is open and not kept stays behind
guide-place-taken-twice what is found in an exercise gets the empty place
guide-started-over-too-soon “Started over” is said once it is true
guide-stays-broken a guide whose files are missing
guide-undo-out-of-sight removed before any folder is chosen
guide-dead-end who has folders and finds nothing in the guide
guide-german-asks-the-english-one a guide in German is searched
guide-goes-on-asking-the-other a guide in German is searched
guide-folders-button-stays “Choose your folders” is there until
CASES
 side_by_side JSR_STEPS_PLANT steps.cjs <<'CASES'
steps-forget-where back returns to the search and the file
steps-keep-forward something new after going back ends
steps-hold-files something new after going back ends
steps-note-on-return a list that stands before its file does
steps-the-same-again scrolling and reading on is no step
steps-jump-from-nowhere scrolling and reading on is no step
steps-each-match-a-step scrolling and reading on is no step
steps-jump-in-the-wrong-file a jump in the file beside goes back in that file
steps-skip-what-lies-over back first leaves what lies over an open file
steps-show-the-first-press several quick presses
CASES
 side_by_side JSR_VIEW_PLANT view.cjs <<'CASES'
sign-not-looked-for a sign alone is looked for
typed-words-without-frame of words typed into the bar the one
typed-words-one-by-one several words or a figure typed
typed-figure-in-a-longer-one several words or a figure typed
rest-of-the-file-on-pointing-only a file says in one line what of it is missing
passage-word-by-word of a kept passage exactly its words
passage-any-word of a kept passage exactly its words
joined-letters-unknown of a kept passage exactly its words
broken-word-joined-with-any-line a line of a scan that ends in a hyphen
broken-scan-word-lost every place of a word is marked
selection-line-below between the words the selection holds
selection-whole-words between the words the selection holds
every-page-asked of a thousand pages only those in sight
hidden-word-marked every place of a word is marked
broken-word-lost every place of a word is marked
scan-words-unplaced a word of a scan is marked
wide-page-shrinks-all one wide page does not make the others small
zoom-forgets-the-hand zooming keeps the point under the pointer
foreign-place-taken a place kept comes back as it was
still-keeps-helper a file standing still gives its helper back
compared-loses-its-helper a third file takes the helper of the one used longest ago
compared-without-helper-unread a third file takes the helper of the one used longest ago
compared-page-stays-empty a third file takes the helper of the one used longest ago
third-file-waits a third file takes the helper
close-leaves-helper a file that is closed gives its helper back
next-stays-on-page next goes from match to match
part-narrower-than-its-row an opened row fills its width
part-shrinks-to-fit-all the opened row shows its match in its own column
part-takes-a-file-helper the opened row shows its match in its own column
part-shows-both-columns the opened row shows its match in its own column
slow-page-stays-away a page that took too long says so
broken-page-asked-again a page that took too long says so
refusal-without-a-way under what can’t be shown
broken-page-without-a-way under what can’t be shown
page-of-many-with-a-way under what can’t be shown
slow-card-keeps-its-helper a page that took too long on a card
slow-card-for-ever a page that took too long on a card
card-wider-than-its-page on a card a page
slow-card-asks-the-same-again a page too heavy for a wide card
slow-card-smaller-than-it-is a page too heavy for a wide card
slow-card-stays-so a card that took too long is asked for
mail-list-shows-another beside a mail stand the found ones
mail-list-with-addresses beside a mail stand the found ones
mail-list-stays-over over a mail its list goes away
list-over-leads-away the arrow keys show the next mail
archive-counts-what-it-does-not-know where not every match is known
archive-list-stands-still the list of an archive goes along
picture-under-the-first-of-its-name a picture of a mail stands under its own name
picture-without-a-name-lost a picture that no heading names
picture-that-never-comes a picture that can’t be had
locked-inside-unsaid a file in an archive that needs its password
attached-opens-the-first each PDF of a mail has a button beside its own name
attached-without-its-mail a PDF in a mailbox is asked for with its mail
attached-keeps-its-helper a PDF of a mail lies over its text
attached-shares-the-keys while a PDF of a mail is open
attached-passage-on-a-page words kept from a PDF of a mail
attached-over-a-comparison a PDF of a mail goes before
part-measures-in-picture-dots an opened row too narrow for all columns
part-one-column-beside-empty-room an opened row too narrow for all columns
part-cuts-long-lines no line of an opened row ends in the middle
passage-in-one-block-only a found line that reaches over a heading
part-silent-without-match an opened row whose words cannot be placed
place-without-scroll where a whole page stands
file-names-the-element a document is built from its words alone
match-ends-at-bold a word that changes to bold
hidden-words-always words a page hides are shown
nearest-line-leads a file opens at the line the search found
first-of-the-block-leads in a log the match on the found line
long-text-built-whole of a long text only what is near is built
guess-moves-the-reader a height guessed wrong does not move
foreign-text-place-taken a place in a text comes back
text-place-loses-its-depth a place in a text comes back
text-next-stops-at-the-end next reaches a match far away
silent-about-the-rest a file too long to be shown whole says so
copy-misses-the-unseen copying a selection takes the words
width-moves-the-text a frame made narrower keeps
text-zoom-forgets-the-match zooming a text keeps the chosen match
title-always what a page calls itself
title-counted what a page calls itself
hidden-loses-its-page a page out of sight for a while stands there again, whether the window was made narrow or another file was in front
rest-stays-empty at rest, a page that comes into sight empty is asked for
view-first-page-above a file stands when the page to be read does
view-stands-with-another-page a file stands when the page to be read does
view-waits-for-a-page-left a file stands when the page to be read does
small-sheet-large standing still in a small place
long-table-uneven the parts of a long table
all-takes-the-window Ctrl . A in a file
all-is-what-is-drawn Ctrl . A in a file
frame-for-every-hand who opens a file with the keyboard sees a frame
photo-in-a-small-box a photo lies in the middle of all the room there is
photo-sticks-to-the-top a photo lies in the middle of all the room there is
photo-hangs-down-on-its-card a photo on a card begins at the upper edge
page-number-cut-below words that end in … in the dark bars keep
photo-colours-the-room-below chosen words are coloured, never the room round the pages
photo-stays-where-it-was a photo lies in the middle of all the room there is
photo-comes-back-too-large a photo that was left as a whole
photo-at-page-width a photo is seen whole
word-page-tiny an upright page of an Office file opens large enough to read, a slide whole
video-without-play a video stands as one still picture with a sign that plays it
video-card-as-far-as-played a video on a card stands as the moment it was found by
photo-says-no-match a photo is seen whole
mail-row-keeps-its-dot a mail names its sender and day
mail-keeps-its-dot a mail names its sender and day
mail-day-loses-the-place a mail names its sender and day
page-drawn-again a page a little larger
match-far-in-its-line-missed a page opens at the match on the line
lands-on-the-first a page opens at the match on the line
mailbox-from-its-start of a mailbox the one found mail
mail-kept-by-its-block of a mailbox the one found mail
mail-read-again-by-its-line of a mailbox the one found mail
mail-under-its-row-by-its-line of a mailbox the one found mail
mail-of-a-gone-mailbox-unnamed of a mailbox the one found mail
mail-gone-to-by-its-line of a mailbox the one found mail
mail-beside-it-taken-for-it of a mailbox the one found mail
mail-beside-it-by-its-line a mail beside another one is asked for by its print
mail-leafed-to-by-its-line a mail beside another one is asked for by its print
mail-beside-it-gone-ends-the-view a mail beside another one is asked for by its print
way-back-by-its-line a mail beside another one is asked for by its print
refusal-without-again a file that cannot be shown says why
refused-stays-refused a file that was not read yet is shown at the found place
text-stays-unread a file that was not read yet is shown at the found place
read-late-at-its-start a file found by its name stands at its first match once it is read
read-late-moves-the-reader a file found by its name stands at its first match once it is read
renewed-page-goes-first a scan whose words come later keeps its pages
mail-steps-nowhere of a mailbox the one found mail
mails-of-the-last-search of a mailbox the one found mail
other-mail-not-a-step of a mailbox the one found mail
pages-in-spite without page previews
every-slide-asked a photo stands under its slide
photo-moves-the-reader a photo stands under its slide
jump-without-moving next goes from match to match
words-painted-while-typing the unseen words rest while somebody types
words-while-typing while somebody types
pages-while-typing while somebody types
count-while-typing while somebody types
words-of-unseen-pages while somebody types
scan-words-twice a word the page has itself
slide-photo-lost a photo stands under its slide
still-file-counts-as-opened a file that nobody opened is asked for as such
tried-again-without-the-keys a file that cannot be shown says why
refused-pages-stay-empty a file that cannot be shown says why
put-away-called-gone what is only put away
closed-file-goes-on-standing a file that is closed gives its helper back
standstill-unsaid a view is said to stand only after
heavy-unsaid a file says in one line
stands-before-painted a view is said to stand only after
stands-while-it-builds a view is said to stand only after
limits-unsaid a file says in one line
part-silent-about-limits the part under a result hands on
turning-offered-always a scan on its side is turned
turned-page-keeps-its-shape a scan on its side is turned
turning-loses-the-match after turning, the chosen match
turned-page-back-on-its-side a turned page stays turned
sideways-scan-as-it-lies which way a scan lies
any-photo-turned a photo whose lines say nothing
upright-page-keeps-its-shape a scan that lies on its side stands
part-as-it-lies the part of a scan on its side
cut-line-copied-in-pieces a line that comes in several blocks
everything-in-the-window Ctrl . A in a file
cover-below the saved cover of a letter without words
cover-in-spite the saved cover of a letter without words
empty-file-still-opening a file without words
cover-only-with-words the saved cover of a letter without words
long-text-from-its-start a file too long to be shown whole is opened
row-from-its-start a file too long to be shown whole is opened
lines-that-begin-alike of many lines that begin alike
place-out-of-reach a file too long to be shown whole is opened
left-out-unmarked a file too long to be shown whole is opened
text-part-leaves-the-column the opened row of a wide table
text-part-keeps-helper the opened row of a text shows
difference-unmarked-on-a-page what is different on a page is marked
page-that-comes-late-stays-off a difference on a page that is not here yet
pages-not-said-beside beside another file the words of all pages
part-of-the-pages-as-all beside another file the words of all pages
missing-words-without-a-place a difference in a text is marked inside its line
text-difference-unmarked a difference in a text is marked inside its line
text-not-said-beside a difference in a text is marked inside its line
text-difference-out-of-sight a difference far down in a text
picture-place-as-it-is a picture takes over the size and the place
words-instead-without-the-keys the keyboard stays in a file whose words come instead
locked-without-the-sentence a file that cannot be shown says why
bar-sign-that-hides-its-key the bar of a file has a drawn sign
CASES
 side_by_side JSR_SLIDE_PLANT slide.cjs <<'CASES'
slide-stands-before-its-pictures a slide counts as being drawn
small-picture-stands-too-early a small picture counts as being drawn
small-pictures-in-spite after something unknown stopped
slides-or-nothing where the slides cannot be drawn
fallback-asks-the-same where the slides cannot be drawn
slides-in-spite with previews switched off
broken-word-in-one-box the marks stand on the words
bold-cuts-the-word the marks stand on the words
paragraphs-run-together two paragraphs are two words
bullet-is-a-word two paragraphs are two words
notes-stay-shut a match in the notes opens them
marks-over-shut-notes a match in the notes opens them
sharper-slide-shuts-notes a slide that comes again
sharper-slide-loses-marks a slide that comes again
plain-slide-asked-again a slide without a picture
all-text-made-small only text that was made to fit
wide-text-spills only text that was made to fit
gap-looks-complete what cannot be drawn stands
lost-picture-unsaid a picture that could not be painted
cut-slide-unsaid a slide with more on it
missing-words-spill what cannot be drawn stands
hidden-slide-unsaid a slide the show skips
empty-lines-shrink-it empty lines at the end
drawn-as-an-icon a drawing kept as orders
one-line-broken text written on one line
drawing-without-its-cuts a cut in many cuts is one area
drawn-word-is-none a drawing kept as orders
drawn-word-by-its-range the mark of a word in a drawing
drawn-word-marked-short the mark of a word in a drawing
letters-without-their-line letters keep the line
painted-ground-lost letters keep the line
blend-from-the-middle letters keep the line
lost-part-unsaid a drawing whose large picture
tone-lost a picture keeps its tone
size-forgets-the-point a slide grows with its page
row-without-its-notes the opened row shows the words
shadows-without-limit soft shadows, changed colours and dashes go
blur-weighed-as-its-shape soft shadows, changed colours and dashes go
changed-colours-without-limit soft shadows, changed colours and dashes go
dashes-without-limit soft shadows, changed colours and dashes go
yellow-lost-in-the-move the yellow under a found word stays
slide-however-heavy a slide that costs too much shows its words
picture-words-lost words in the picture of a slide are found
picture-words-anywhere words in the picture of a slide are found
picture-words-lost-with-the-look a slide that costs too much shows its words
picture-words-lost-in-the-row the opened row shows the picture that holds
slides-called-pages a slide is called a slide
number-of-the-slide-above a slide is called a slide
heavy-slide-on-a-card a slide that costs too much
heavy-slide-empty a slide that costs too much shows its words
refused-slide-without-words of a slide that is refused its words
cuts-in-cuts-without-end a cut in many cuts is one area
straight-cuts-not-joined a cut in many cuts is one area
cut-away-and-still-drawn a cut in many cuts is one area
every-font-looked-for a slide asks for no more fonts
box-after-box-made-to-fit text is made to fit together
made-to-fit-without-end text is made to fit together
many-things-at-once many things come some at a time
standstill-unseen many things come some at a time
late-painting-unseen many things come some at a time
slow-at-first-for-good a page that was slow only at first
laid-out-before-it-is-parted a heavy page is parted before
slow-known-by-its-row many things come some at a time
cover-tries-the-slow-one many things come some at a time
row-tries-the-slow-one many things come some at a time
two-heavy-pages-at-once many things come some at a time
every-heavy-page-tried many things come some at a time
long-text-made-to-fit a very long text keeps the size
costly-page-stands-unseen a page that costs much stands only
words-cut-unsaid many things come some at a time
range-for-every-word the words of a slide are measured with one
lost-shadows-unsaid soft shadows, changed colours and dashes go
slow-slide-drawn-again many things come some at a time
slide-however-much a slide with more on it than the window
row-however-much a slide with more on it than the window
pen-without-its-width a thick pen on many short strokes
drawn-pen-without-its-width a thick pen on many short strokes
picture-loaded-everywhere a picture shown hundreds of times
large-picture-loaded-again a picture shown hundreds of times
repeated-picture-whole a picture shown hundreds of times
repeated-tile-loaded a picture shown hundreds of times
repeated-pictures-nowhere a picture shown hundreds of times
repeated-picture-over-its-shape a picture shown hundreds of times
lender-of-many-pages-unused a picture shown hundreds of times
lent-picture-made-anew a picture shown hundreds of times
switched-off-shape-lost words in a shape that is switched off
words-beside-unsaid words in a shape that is switched off
button-for-what-nobody-wrote words in a shape that is switched off
label-over-the-words the label of a hidden slide
cover-keeps-the-helper for its row the found slide is built small
cover-other-slide for its row the found slide is built small
cover-silent for its row the found slide is built small
cover-however-large a small picture is made in short steps
cover-forgets-it-was-slow a small picture is made in short steps
cover-made-to-fit-for-ever a small picture is made in short steps
cover-made-to-fit-at-once a small picture is made in short steps
cover-fonts-at-once a small picture is made in short steps
found-laid-anew-nothing found letters are dark on yellow
row-shows-nothing the opened row shows the words
found-word-hidden found letters are dark on yellow
found-word-hidden-in-the-row found letters are dark on yellow
CASES
 side_by_side JSR_SHEET_PLANT sheet.cjs <<'CASES'
whole-sheet-built of a long sheet only the part in sight
every-cell-asked a row is asked before its cells
later-rows-unmarked rows that come later for a part in sight
end-overtakes-the-rows rows that come later for a part in sight
open-sheet-chosen-a-step choosing the sheet that is open is no step
sheet-stays-unread a sheet that was not read yet comes once it is
headings-scroll-away letters and numbers stand around the cells
tall-headings-fill-the-window headings higher than half of the window
joined-cells-apart cells that are one stand once
found-cell-out-of-sight the found cell stands in sight
any-match-will-do of several matches the one
words-stop-at-their-cell words reach over empty neighbours
words-over-full-cells words reach over empty neighbours
cut-number-looks-whole a number too wide for its column
hidden-match-stays-hidden a hidden row the search found something in
every-part-builds-again rows that come later are added
late-rows-stay-out rows that come later for a part in sight
every-part-builds-by-itself rows that come one part after the other are built once
late-rows-while-typing rows that come one part after the other are built once
landing-builds-twice the place a file opens at is built once
columns-move-under-the-cells columns stay where they are while more rows come
place-not-kept a sheet comes back at the place
choice-into-hidden-rows the arrow keys go from cell to cell
copied-words-run-together chosen cells are copied as cells
sheets-or-nothing where the sheets cannot be shown
sheets-in-spite with previews switched off the words
part-as-sheet the opened row of a result asks
comments-out-of-reach comments and other words beside the cells
cut-words-stay-cut a chosen cell whose words are cut
cut-file-unsaid a workbook of which only the beginning
left-out-rows-unsaid rows of a long list that are left out are said to be
list-from-its-beginning of a long list the part around the found line is asked for
line-left-out-stays-out a line of a long list that did not come is fetched
tab-without-a-name a list of values is a sheet without a tab
list-as-words a file of values between commas opens as a sheet
sheet-wears-a-slide-name a sheet wears no name
cut-file-said-twice where the line above says that the file was read in part
middle-words-cut words in the middle of several cells
far-things-asked-for what lies on the cells stands at its place
lost-thing-unsaid a thing that cannot be shown says so
words-on-things-unfound words on a thing are found where they stand
match-on-a-thing-out-of-sight words on a thing are found where they stand
marks-gone-with-the-old-view the marks on a thing stay
marks-hide-the-letters found letters on a thing are dark on yellow
things-gone-for-good a quiet view lets the helper go
quiet-picture-keeps-its-helper a quiet view lets the helper go
chart-sheet-cut-off a chart that is a sheet of its own
standing-words-upside-down standing words are written upwards or downwards
cells-without-end of a sheet whose cells are dots
cells-in-one-turn many cells are built in turns
cells-around-without-end of a long sheet only the part in sight
cells-while-typing many cells are built in turns
long-words-written-whole of words much longer than their cell
long-words-from-their-beginning of words much longer than their cell
line-for-every-cell the lines between cells are few strokes
late-row-keeps-its-height rows that come later for a part in sight
things-without-end things on a sheet have a limit together
things-painted-without-end what things on a sheet cost to paint
things-keep-their-shadows what things on a sheet cost to paint
some-things-with-shadows what things on a sheet cost to paint
left-out-asked-again what things on a sheet cost to paint
first-row-that-begins-alike of several matches the one
cells-stand-before-they-do a sheet counts as being drawn until its cells
late-rows-stand-before-they-do while rows that came wait to be built
thing-stands-before-it-does a sheet counts as being drawn until its cells
small-sheet-called-gone a sheet that is closed is told to be gone
closed-sheet-still-drawn a sheet counts as being drawn until its cells
picture-forgotten a picture far away is let go, and asked for anew
picture-for-each-place one picture on many places of a sheet is kept once
picture-in-every-size one picture on many places of a sheet is kept once
pictures-without-end pictures on a sheet have a limit together
pictures-asked-without-room pictures on a sheet have a limit together
pictures-while-typing while somebody types no more pictures are asked for
pictures-kept-for-good a picture far away is let go, and asked for anew
things-weighed-as-pages a thing on a sheet is weighed as large as it stands
things-left-out-unsaid things on a sheet have a limit together
things-while-typing things on a sheet have a limit together
things-in-one-turn things on a sheet have a limit together
cover-in-one-turn the small picture of a sheet comes in short steps
cover-while-typing the small picture of a sheet comes in short steps
cover-however-full the small picture of a sheet comes in short steps
cover-laid-out-before-its-fonts the small picture of a sheet comes in short steps
cover-squeezes-its-things things in a small picture keep their size
cover-of-another-sheet the small picture shows the sheet the words were found on
cover-before-its-rows the small picture of a sheet waits for the rows
cover-waits-for-all-rows the small picture of a sheet stands once the rows
cover-without-its-pictures the small picture waits for what lies
cover-waits-for-ever the small picture does not wait for ever
cover-keeps-its-helper the small picture stays when its helper goes back
cover-failure-unsaid where no small picture can be made
only-single-rows-marked the cells that are different are marked
difference-on-another-sheet-lost a difference on a sheet nobody opened yet
sheet-not-said-beside beside another file a workbook says its sheets
other-tab-unsaid beside another file a workbook says its sheets
CASES
 side_by_side JSR_PAPER_PLANT paper.cjs <<'CASES'
paper-row-cut-across a row that goes on over the page
paper-pages-after-a-row-empty a row that goes on over the page
paper-beside-a-table-lost what stands beside the text is kept
paper-beside-at-the-end-lost what stands beside the text is kept
paper-beside-on-the-page-before what stands beside the text is kept
paper-head-as-high-as-its-picture the text of a page goes around
paper-text-under-the-picture-of-the-head the text of a page goes around
paper-table-under-the-picture-of-the-head the text of a page goes around
paper-number-under-the-picture beside a thing a paragraph keeps the room
paper-every-line-measured where a page ends is not asked for
paper-narrow-cell-counted-wide where a page ends is not asked for
paper-endless-things-in-a-head endless things beside the words
paper-signs-of-their-own-font the signs of a sign font
paper-refused-forgets-its-page a Word file whose pictures were asked for anew and refused
paper-stands-while-it-is-set a document counts as being drawn
paper-line-lost a paragraph is cut between its lines
paper-single-line-left a paragraph is cut between its lines
paper-line-twice a paragraph is cut between its lines
paper-heading-alone a heading goes with the text below it
paper-break-ignored a heading goes with the text below it
paper-foot-lost every page has its head and its foot
paper-page-unnumbered every page has its head and its foot
paper-note-lost a note stands at the foot
paper-table-head-once a long table goes on over the pages
paper-row-lost a long table goes on over the pages
paper-endless a file without end has an end
paper-cut-unsaid a file without end has an end
paper-beside-lost what no page shows stands
first-words-are-enough it opens at the page
nearly-the-same-will-do it opens at the page
most-like-forgotten it opens at the page
only-before-the-match it opens at the page
paper-waits-for-the-end a long file is shown before
paper-pages-promised a long file is shown before
paper-reader-pulled-away a long file is shown before
paper-picture-not-put a picture is asked for once
paper-lost-picture-asked-again a picture is asked for once
paper-helper-kept a view that stands still
found-page-at-one-go to look for the page
paper-tables-in-tables-kept a cell without end goes on
paper-cell-without-end a cell without end goes on
paper-line-through-a-cell a cell without end goes on
paper-cell-beside-too-short a cell without end goes on
paper-table-in-one a cell without end goes on
paper-box-without-end of a box or a head only as much
paper-rest-lost of a box or a head only as much
paper-head-without-end of a box or a head only as much
paper-heads-kept-for-ever heads that were set are not all kept
paper-every-font a file asks for no more fonts
paper-loads-each-picture a picture is asked for once
paper-things-however-heavy things that cost too much to paint
paper-words-in-boxes-unweighed things that cost too much to paint
paper-frames-unsaid things that cost too much to paint
paper-cover-with-a-gap a small picture stops where its sheet is full
paper-cover-without-its-things things that cost too much to paint
paper-cover-waits a small picture that would hold the window
paper-cover-while-typing while somebody types nothing is made
cover-while-typing while somebody types nothing is made
cover-fonts-while-typing while somebody types nothing is made
paper-cover-however-large a small picture that would hold the window
paper-cover-endless-head a small picture that would hold the window
paper-cover-tables-in-tables a small picture that would hold the window
paper-cover-tabs-for-nothing a small picture that would hold the window
paper-cover-past-its-sheet a small picture that would hold the window
paper-cover-without-picture for its row the first page is built small
paper-or-nothing where the pages cannot be made
paper-piece-however-slow where text takes long to be set
paper-rare-letters-at-once of letters that have to be looked for
paper-page-however-slow a page that holds the window is shown without
paper-given-up-at-once a page that holds the window is shown without
paper-slow-page-called-a-slide a page that holds the window is shown without
paper-shadows-gone-unsaid things that cost too much to paint leave a frame
paper-lines-as-head beside another file a page without head and foot says that it has none
paper-head-as-text beside another file a page says which of its words
CASES
 side_by_side JSR_DIFFER_PLANT differ.cjs <<'CASES'
numbers-of-no-weight a changed number and an added word
line-ends-count a line that ends elsewhere is no difference
page-numbers-count other pages, with their numbers
heads-count a line at the top of every page is told once
list-numbers-count the number before a line counts only
moved-told-twice a paragraph at another place is told as moved
sentence-from-its-middle a new sentence is marked from its own beginning
changes-in-shreds words that are the same only by chance
other-marks-unsaid a comma can change what a line says
case-counts-between-kinds between two kinds of file capitals and commas
brackets-of-no-weight in code every sign counts
strangers-compared the words above two files tell each outcome
unread-as-difference what was not read of one file
place-on-the-next-line where only the other file says something
whole-in-one-turn a long file is compared in many short turns
without-end a file with more words than can be compared
rows-by-their-number a new row in a table is one difference
column-in-every-row a new column is one difference
cells-one-by-one what was changed in one row is one difference
sheets-by-their-number sheets belong together by their names
order-unsaid the same rows in another order
number-as-it-is-written 18.40 in one kind of table
place-by-the-share a place in one file is found in the other
drawn-in-another-order a page that is drawn in another order
comparing-while-typing comparing rests while somebody types
comparing-in-one-go comparing gives the window back
comparing-goes-on-closed closed, nothing goes on
old-marks-stay a file that is read again loses its marks
compared-again-for-nothing a file that says the same once more
steps-stop-at-the-end next and previous go through the differences
steps-from-the-top the first step goes to what stands in sight
steps-apart at a step the same place stands at the same height
both-lead the file that somebody moves leads
ends-apart at the beginning of one the other stands
opened-place-left-alone one that was opened at a place
photos-apart two pictures keep the same size and place
photos-without-words-said two pictures without words are only looked at
part-unsaid the words above two files tell each outcome
keys-taken-from-a-field Alt with an arrow goes to a difference
cell-of-a-list-unmarked beside a text the cells of a table
opens-at-no-difference two files put beside each other to be compared
opens-over-the-hand two files put beside each other to be compared
found-words-loud-beside found words are silent in both files
CASES
 side_by_side JSR_DRAW_PLANT draw.cjs <<'CASES'
draw-pressed-twice-undoes a double press on Draw takes nothing back
draw-pressed-twice-ends-it a double press on Draw takes nothing back
draw-ended-twice-presses-on a double press on Done
draw-over-what-plays what plays on a card stops when drawing begins
draw-nothing-and-silent on a file that is read as text the pen says once
draw-note-runs-over-the-page a note begun at the very edge of a page
draw-writing-made-clean writing and scribbling stay as they were drawn
draw-star-as-a-triangle what comes close to a shape as a whole
draw-boxes-as-ovals a shaky line
draw-thinned-too-far a long stroke is told in few points
draw-turned-the-other-way what is drawn stands on a turned page where it was drawn
draw-long-word-runs-on typed words go on in the next line at the same letters everywhere
draw-numbers-begin-anew each one has a number of its own that is higher than all before it
draw-message-too-long no message is longer than the window takes
draw-pieces-as-many-steps the pieces of one act belong together
draw-older-news-counts news from before the last stroke takes nothing away
draw-refused-stays-in-sight a stroke that was refused goes from sight
draw-refused-asked-without-end a refused stroke that was never counted
draw-refused-takes-the-next-one what is drawn after a refused stroke stays in sight
draw-older-news-not-asked-again older news is asked for once more
draw-on-a-file-not-kept-lost a file that is not kept is kept with the first stroke on it
draw-typed-on-a-file-not-kept-lost what is typed on a file that is not kept would keep it
draw-clean-at-once held still a stroke becomes clean
draw-never-clean held still a stroke becomes clean
draw-clean-too-soon let go of soon it stays as it was drawn
draw-wheel-scrolls-too scrolling while a stroke is held never scrolls
draw-wheel-for-all scrolling makes the held stroke thicker
draw-escape-keeps-it Escape drops the stroke
draw-second-finger-keeps-it a second finger drops the stroke and moves the paper
draw-lost-with-the-focus a stroke under way when the window loses the keyboard is kept as far as it came
draw-on-the-first-page-it-meets a stroke belongs to the page most of it lies on
draw-mostly-beside-the-card a stroke mostly beside a card lies on the ground
draw-place-of-a-turned-page what is drawn stands on a turned page where it was drawn
draw-words-not-followed the highlighter runs straight along the words it was drawn over
draw-rubbed-in-many-steps rubbed out in one go is one step back
draw-rubber-jumps a quick hand rubs out what lies between two places of it
draw-moves-one-letter a word written in several strokes is moved as one
draw-moved-off-its-page nothing is moved off its page
draw-moved-and-lost a move that is broken off leaves it where it lay
draw-typed-word-lost typed words are kept as they stand
draw-empty-text-kept a text without a word is none
draw-half-typed-untold what is being typed is told as it stands
draw-held-stroke-untold a stroke still held is told as it stands
draw-dropped-and-kept a stroke that is dropped is not kept
draw-letters-search a letter while drawing chooses a tool and is no search
draw-keys-dead-after-a-stroke a button pressed with a key works also after a stroke
draw-hand-beside-the-pen beside a real pen the fingers only move the paper
draw-loose-drawing-stuck with the pen put away a drawing on bare ground is still taken by the hand
draw-loose-under-a-card a card over a drawing is the one that is pressed
draw-unseen-and-touched hidden drawings are not touched
draw-on-every-file mails
draw-looks-in-all-files while a file is drawn on Ctrl.F looks in it
draw-keys-not-for-the-file while a file is drawn on the keys scroll
draw-keyboard-left-behind after drawing the keyboard is with the file that is read
CASES
 side_by_side JSR_SPACE_PLANT space.cjs <<'CASES'
space-gone-card-tells-its-place a Space with files is removed only after a second answer
space-card-stops-when-opened what plays on a card is handed to its file
space-new-one-stays-empty cards moved to a new Space lie in it
space-new-one-offered-once cards moved to a new Space lie in it
space-drawings-gone-unsaid a card that goes with drawings on it is said to
space-drawings-left-behind an open file that is kept no longer shows no drawing
space-kept-and-drawn-in-two-steps a file and the first stroke on it are kept as one step
space-found-in-pieces files of lost cards that lie elsewhere now
space-found-asked-for-ever files of lost cards that lie elsewhere now
space-found-place-untold where they are now is said in few words
space-found-twice-counted where they are now is said in few words
space-found-comes-back put away, the line comes back only
space-found-not-on-the-card a lost card offers the place its file has now
space-found-earlier-for-all an earlier version is offered on its card alone
space-found-loss-unsaid what could not go on is said
space-ground-closes-both a press on the ground beside the one open file closes it
space-moved-to-the-old-place moved cards take the free place
space-group-forgotten-on-the-way moved cards take the free place
space-long-names-alike a long name on the button of the Spaces
space-long-name-untold a long name on the button of the Spaces
space-new-keeps-the-button a new Space is named and then the search
space-half-typed-untold the half typed name of a Space
space-search-for-it-stays looking for a file that is gone puts
space-copied-as-chosen cards are copied in the order they are read
space-passages-without-headings cards are copied in the order they are read
folder-of-the-guide the Space “How it works” is not offered as a folder
folder-twice-at-once no second folder is offered while one is saved
folder-announced-at-once a folder that is being saved says how far it is
folder-goes-on-unsaid a folder that is being saved says how far it is
folder-stop-stays a folder that is being saved says how far it is
folder-end-untold the end of saving a folder says what is not in it
folder-stopped-as-saved a folder that was stopped is never called saved
space-too-much-on-pointing saved Spaces that can’t be used are said
space-back-to-another-card a file goes back to the card
space-two-travel-at-once a file goes back to the card
space-looked-at-is-drawn kept files that are looked at again
space-looked-at-elsewhere-is-drawn kept files that are looked at again
space-name-built-anew while kept files are looked at
space-choosing-closes choosing another Space leaves the file being read at hand, to keep it there
space-removed-unasked a Space with files is removed only after a second answer
space-one-card-no-group a group can begin with one card
space-group-in-a-group a group can begin with one card
space-sorts-the-grouped cards sorted by topic are one step
space-suggested-for-ever cards sorted by topic are one step
space-suggestion-stays cards sorted by topic are one step
space-kept-beside-the-group a passage goes into the group
space-month-against-the-hand in a Space that goes by its months
space-card-without-its-day in a Space that goes by its months
space-day-among-cards-without in a Space that goes by its months
space-month-of-another-space in a Space that goes by its months
space-month-over-what-lies-there in a Space that goes by its months
space-day-lost-on-the-way in a Space that goes by its months
space-passage-beside-the-group a passage goes into the group
space-keyboard-lost taking out the last card by keyboard
space-trouble-silent saved Spaces that can’t be used
space-trouble-again saved Spaces that can’t be used
space-elsewhere-unnamed what is kept in another Space is known
space-undo-stays-offered a step back is asked of the native side
space-undo-of-another-change an offer to undo ends with the next change, whatever that is
space-late-passage-offered an offer to undo ends with the next change, whatever that is
space-undo-key-typed the keys for undo mean the Space until something is typed in the search field
space-undo-place-unsaid a removed Space can be brought back and is in front again, unless another was chosen since
space-undo-stays-elsewhere a removed Space can be brought back and is in front again, unless another was chosen since
space-undo-moves-later a removed Space can be brought back and is in front again, unless another was chosen since
space-removed-in-silence a removed Space can be brought back and is in front again, unless another was chosen since
space-removed-keyboard-lost a removed Space can be brought back and is in front again, unless another was chosen since
space-added-outside-the-steps an offer to undo ends with the next change, whatever that is
space-turns-unsaid the keys for undo mean the Space until something is typed in the search field
space-undo-here-only a step back is asked of the native side
space-undo-key-always a step back is asked of the native side
space-many-steps what is done to several cards at once is one step
space-place-lost-while-it-opens a card shows the found place
space-place-of-what-is-not-seen a card shows the found place
space-passage-twice words taken from an open file become a card
space-passage-in-the-names words taken from an open file become a card
space-added-said-again what an assistant added to one of theirs
space-added-answer-lost what an assistant added to one of theirs
space-added-undo-takes-all shown first, what was added
space-added-shown-for-good shown first, what was added
space-added-by-the-first-count more that comes before the person answered
space-added-gone-behind-another more that comes before the person answered
space-added-stays-asked kept, or answered in another window
space-added-closes-another kept, or answered in another window
made-laid-again-and-again what an assistant put together is laid out when the person first sees it
made-laid-for-good-too-soon while its files are still looked at
made-change-before-the-layout a change of the person comes after the places
made-jumps-as-letters-come until its letters are there
made-measured-before-it-is-drawn what came while its letters
made-sized-before-it-is-drawn a window that gets its size
made-undated-for-a-moment news of a file leaves its card
made-group-unknown-to-its-cards its cards know the heading over them
made-opens-by-itself a new one is offered below, and opens only when the person says so
space-mail-asked-as-its-mailbox a mail is asked for as that mail
space-pressed-card-waits a card opened while the kept files are still looked at is asked for at once
space-leafed-mail-not-meant a mail is asked for as that mail
space-mail-at-its-old-place a kept mail opens at itself
space-mail-opened-by-its-line a mail is asked for as that mail
space-leafed-mail-stays a mail is asked for as that mail
space-mended-card-beside-the-file a file kept for a lost card becomes that card
CASES
 side_by_side JSR_MADE_PLANT made.cjs <<'CASES'
made-year-twice a card says its day, and the year only where
made-month-by-the-year-alone a day finds its month
made-month-of-one-heading a day finds its month
made-month-in-english-only a day finds its month
made-month-without-year a day known only by its month
made-days-mixed in a group the days go down
made-groups-mixed the groups follow each other
made-cards-on-another no card lies on another
made-one-shape-for-all a wide window gets a wide Space
made-loose-first what is in no group stands after all of them
made-old-is-news those that were there when the window opened
made-news-stays news of one that is gone
CASES
 side_by_side JSR_SPACE_PLANT files.cjs <<'CASES'
copied-texts-as-files cards with a file are copied as files by naming the cards
copied-missing-unsaid cards with a file are copied as files by naming the cards
page-of-a-word-file a card offers what its result offers
space-leaving-on-pointing a left-out card says where it stands
file-keys-only-on-results the keys for one file mean the open file
find-from-the-head-means-the-search the keys for one file mean the open file
space-passage-is-a-second-file a passage beside its file
space-side-names-cut side by side, each file keeps the end
copy-files-beside-a-passage-as-names cards with a file are copied as files
copy-loses-one-unsaid cards with a file are copied as files
copy-by-the-cards-alone Ctrl and C copies the chosen cards
copy-needs-a-choice Ctrl and C copies the chosen cards
mail-step-by-its-line back and forward inside a mailbox name the mail
mail-in-a-kept-place back and forward inside a mailbox name the mail
space-passing-stays back brings the file before at its page, and what nothing names is given back
space-keep-reopens the next file takes the place of the one before, and a kept one stays without being opened anew
space-page-forgotten a kept file opens at the page it was left at
space-shows-closed a file that can’t be shown says why in a few words and shows nothing of itself
space-old-contents-stay new contents are opened anew at the place that was read
space-keeps-the-old-reading a file opened before it was read is brought up to its reading in place
space-renews-without-need a file opened before it was read is brought up to its reading in place
space-tries-for-ever a file that fails while it is drawn is tried once more, then says so
space-open-file-forgotten after a restart what stood large is opened again
space-again-takes-the-keyboard after a restart what stood large is opened again
space-late-answer an answer that comes after something else was opened changes nothing
space-same-names two files of one name are told apart by their folders
space-same-folder-names two files of one name are told apart by their folders
card-without-its-path a card offers what its result offers
card-without-its-properties a card offers what its result offers
card-compares-with-itself a card offers what its result offers
space-back-at-start back brings the file before at its page, and what nothing names is given back
space-stands-early the list hears once a page stands on the right
space-other-kind-opened a kind that has no view yet can be kept
space-waits-for-a-lost-file what travelled goes
space-waits-for-a-kind-without-view what travelled goes
head-without-its-folder what anyone wants first
card-without-its-subject what anyone wants first
mail-without-subject-to-its-folder what anyone wants first
space-viewer-not-told-which-file after a restart what stood large is opened again
space-saved-text-unsaid of a file that is gone its text
space-saved-text-asked-as-the-file of a file that is gone its text
space-lost-mail-is-another of a file that is gone its text
space-lost-file-offers-keep a file that is gone is not offered to be kept, and a kept one can still be taken out
space-saved-text-of-any-file a file that can’t be shown says why in a few words
space-saved-text-left-behind the text from the last check goes
space-waits-for-a-refused-file what travelled goes
space-beside-no-step a card opened is a step
space-keeper-unsaid a mail inside a mailbox says which program keeps it
space-pane-keeps-name nothing of a file left out of Search is named any more, in its open frame either
space-menu-keeps-name a menu that names a file left out meanwhile goes away
space-left-out-named nothing of a file left out of Search is named any more, in its open frame either
space-escape-dead Escape in an open file closes it
space-escape-in-the-page Escape in an open file closes it
space-escape-twice Escape in an open file closes it
space-card-not-found-again Escape in an open file closes it
space-list-stays-open the results fold away when a file opens
space-view-not-beside the results fold away when a file opens
space-passage-not-found-again Escape in an open file closes it
passage-cut-in-a-word a passage is kept in whole words and whole lines
passage-lines-of-the-page a passage is kept in whole words and whole lines
passage-tab-refused a passage is kept in whole words and whole lines
passage-too-long-unsaid a passage is kept in whole words and whole lines
space-passage-unmarked a passage opens its file at the page
space-passage-from-the-start a passage opens its file at the page
space-quote-without-source a passage opens its file at the page
unlike-files-offered-first the files most like it are offered first
keyboard-in-the-other-of-two of two that are compared the one that came has the keyboard
escape-closes-the-other-of-two of two that are compared Escape closes
folder-lost-when-opened a file opened from results of one name
no-find-in-the-menu the menu of an open file finds in it
keyboard-lost-when-opened-anew a file that is opened anew has the keyboard again
keyboard-taken-when-opened-anew a file that is opened anew has the keyboard again
compared-one-by-one two files named anywhere come beside each other at once
compared-from-the-start two files named anywhere come beside each other at once
compared-anew-each-time new contents are opened anew
cards-never-compared two chosen cards are compared from their menu
gone-card-compared two chosen cards are compared from their menu
pair-outlives-its-file closing one of two files keeps the other
left-one-is-nobodys closing one of two files keeps the other
second-one-never-given-back back brings the file before at its page
found-words-stay-unseen where two have no room beside each other
both-seen-without-room where two have no room beside each other one is seen
left-one-unseen where two have no room beside each other one is seen
line-stays-behind where two have no room beside each other one is seen
wider-window-unnoticed where two have no room beside each other one is seen
nothing-to-pick-from a card offers what its result offers
marks-of-an-old-search found words are marked while they are what is searched for
passage-mark-goes a passage opens its file at the page
CASES
 side_by_side JSR_PARTS_PLANT parts.cjs <<'CASES'
menu-names-alike a long name in a menu keeps its end
menu-cut-name-untold a long name in a menu keeps its end
name-half-typed-untold what is typed into a name is told
name-told-for-good what is typed into a name is told
sign-off-its-middle every sign stands in the middle of its field
sign-parts-run-together every sign stands in the middle of its field
escape-first-first Escape closes what was opened last
escape-from-anywhere Escape closes what was opened last
escape-held-closes-all Escape closes what was opened last
drag-at-once pulling with the hand
drag-marks-text what the hand comes over
drag-not-given-back pulling with the hand
drag-ends-in-a-click pulling with the hand
escape-then-a-click pulling with the hand
drag-hangs-on pulling with the hand
menu-out-of-the-window a menu stands at its button
menu-behind-the-dialog a menu stands at its button
menu-keyboard-lost a menu stands at its button
menu-two-at-once a menu stands at its button
popup-read-over-the-results a few pieces stand beside their button
popup-press-does-two-things a few pieces stand beside their button
popup-gone-with-the-window a few pieces stand beside their button
notice-on-the-offer an offer to take something back
notice-goes-on-over-another news stays until it is answered
notice-goes-on-painted-anew what goes on says how far it is in place
notice-goes-on-behind-the-news news stays until it is answered
notice-keyboard-lost an offer to take something back
notice-goes-unanswered an offer to take something back
notice-news-lost-behind-an-offer news stays until it is answered
notice-last-news-first news stays until it is answered
notice-looked-at-is-answered news stays until it is answered
notice-news-over-the-results news stays until it is answered
name-kept-on-escape a name is kept on Enter
name-ends-while-composing a name is kept on Enter
item-in-another-order what can be done with an item
item-offers-the-missing what can be done with an item
item-line-first what can be done with an item
hidden-asked-for-others to show or hide something costs nothing elsewhere
own-corner-again what the window looks like
made-measured-from-afar a card is measured at full size
own-escape-again what the window looks like
command-of-another-key a key has one name
command-kept-by-a-field a key has one name
words-lost-under-the-pointer a button on a ground of its own
words-too-pale words can be read on every ground
pointing-hardly-shows words can be read on every ground
unshown-more-only-on-pointing what can’t be shown says why
unshown-act-presses-what-is-below what can’t be shown says why
tip-of-another-ground words can be read on every ground
ground-that-is-gone words can be read on every ground
ground-that-is-gone-in-a-script words can be read on every ground
sample-page-behind the page that shows every shared part
sample-page-without-its-letters the page that shows every shared part
CASES
 side_by_side JSR_MOVE_PLANT move.cjs <<'CASES'
move-next-one-left-over what starts at the end
move-drawn-each-time what many reasons draw anew
move-last-one-lost what many reasons draw anew
move-starts-over a new aim goes on
move-far-as-quick what goes farther
move-farther-without-end what goes farther
move-swallowed-by-a-busy-moment a busy moment
move-waits-for-every-picture a busy moment
move-never-ends a busy moment
move-calm-unasked with less movement
move-wave-too-long cards laid out anew
move-aim-with-more a closing file goes back
move-hand-pulled-back the hand always wins
travel-empty-on-the-way a file opened from a card
travel-words-blown-up a card of words
travel-words-beside-a-hole a card of words
travel-words-over-words a card of words
travel-words-larger-each-turn closing a file that is still opening
travel-gone-too-soon a result sets out with the press
travel-page-kept-back a file drawn on its way
travel-stays-where-the-hand-is a file opened from a card
travel-long-and-silent a file opened from a card
travel-old-look-on-the-way-back closing a file that is still opening
travel-real-one-left-cut a file drawn on its way
travel-shadow-nobody-sees a file drawn on its way
travel-shadow-left-off a file drawn on its way
page-shadow-for-every-picture a file drawn on its way
travel-cut-goes-back closing a file that is still opening
travel-for-nobody a result sets out
travel-to-what-is-gone what is on its way to a card that is taken out
move-one-ends-all a movement that fails ends alone
travel-stays-when-it-fails nothing of a file stays over the window
travel-two-of-one closing a file that is still opening
travel-flashes-first a closing file goes back to its card
flight-back-to-the-bar-only a closing file goes back
flight-mailbox-to-another-line a mailbox opened from one of its mails
flight-result-forgotten a closing file goes back
flight-sign-blown-up a result sets out
flight-stays-without-a-file a result sets out
flight-open-one-covered a result sets out
flight-waits-for-another-name a mail that its mailbox does not show
flight-still-travels-when-calm with less movement
CASES
 side_by_side JSR_CUTOUT_PLANT cutout.cjs <<'CASES'
cutout-scan-with-a-rim-cut a scan with a dark rim
cutout-photo-cut of a photo nobody can say
cutout-speck-counts where anything stands on a drawn page
cutout-words-forgotten without anything found
cutout-begins-in-a-line a found part begins between two lines
cutout-end-of-the-page-half-empty near the end of the page
cutout-next-column-seen of two columns the one
cutout-column-under-a-wide-line a line over both columns
cutout-narrow-column-half-beside of three columns one
cutout-cell-alone a cell of a table
cutout-empty-strip-beside-a-column of three columns one stands alone
cutout-beyond-the-page a word that hangs over the edge
cutout-little-blown-up little on a page
cutout-far-marks-first the marks nearest
CASES
 side_by_side JSR_SURFACE_PLANT surface.cjs <<'CASES'
surface-play-as-a-hand pressed it plays there
surface-place-of-the-card-lost pressed it plays there
surface-found-word-heard-for-ever pressed it plays there
surface-passage-plays a video has the sign that plays it
surface-player-over-the-name a video has the sign that plays it
surface-player-goes-with-the-words what plays goes on while its card
surface-long-reason-on-the-card a card says why its file does not play
surface-plays-on-taken-out what plays goes on while its card
surface-plays-on-left-out what plays goes on while its card
surface-unseen-video-stays-small a video nobody has looked at yet
surface-stays-large-afterwards a video nobody has looked at yet
surface-film-in-the-room-of-a-line a video nobody has looked at yet
surface-film-as-low-as-its-line a video nobody has looked at yet
surface-film-covers-for-good a video nobody has looked at yet
surface-line-of-any-height a video has the sign that plays it
surface-playing-picture-stays-small what plays goes on while its card
surface-film-gone-while-it-plays a video nobody has looked at yet
surface-silent-why a card says why its file does not play
surface-words-under-the-player a name with no room at this distance
surface-note-in-the-margin-cut what the person drew in the margin beside the shown part
surface-every-note-widens what the person drew in the margin beside the shown part
surface-note-of-another-page what the person drew in the margin beside the shown part
surface-view-kept-as-shifted a Space is seen again as it was
surface-open-file-forgotten beside an open file its card stays in sight
surface-picture-over-the-next a picture that comes later takes the room below its card
surface-picture-stays-cut a picture that comes later takes the room below its card
surface-arranged-as-cut a picture that comes later takes the room below its card
surface-kept-under-the-results kept from the open results
surface-ground-moves-while-keeping kept from the open results
surface-taking-out-moves-the-rest kept from the open results
surface-larger-type-grows-cards larger type takes no room
surface-larger-type-cuts-names larger type takes no room
surface-frames-run-ahead arranged, no card lies on another
surface-all-at-once pictures are drawn two at a time
surface-out-of-sight-drawn pictures are drawn two at a time
surface-helper-kept a card that is taken away closes its view
surface-mail-as-its-mailbox the card of one mail shows the words
surface-trouble-unasked a picture that cannot be drawn has the file checked once
surface-locked-unsaid a file that cannot be shown says why
surface-locked-and-empty a file that cannot be shown says why
surface-pull-closes a press on bare ground is told
surface-one-press-closes-two a press on bare ground is told
surface-escape-keeps-the-chosen Escape puts a card
surface-escape-leaves-the-card-there Escape puts a card
surface-counts-tries-too a page too heavy to draw
surface-too-heavy-takes-the-picture a page too heavy to draw
surface-white-while-drawn while a picture is drawn
surface-words-gone-while-drawn while a picture is drawn
surface-name-loses-its-end a name with no room
made-note-keeps-its-last-word a name with no room
made-name-under-the-fade a name with no room
made-day-takes-no-line a name with no room
made-note-under-its-edge a name with no room
made-note-over-the-name a card from an assistant says its day
surface-words-travel-as-a-picture a card travels as words
surface-name-stays-cut a name with no room
surface-name-cut-though-it-fits a name with no room
surface-scan-words-first what was read off a scan
surface-nothing-said-while-drawn while a picture is drawn
surface-changed-file-loses-its-words a changed or gone file keeps its last words
surface-gone-card-under-the-next a picture that comes later takes the room below its card
surface-gone-file-loses-its-words a changed or gone file keeps its last words
surface-lost-opens a click opens a file that can be shown
surface-move-unsaved the chosen cards move together
surface-moves-one-only the chosen cards move together
surface-never-compares two chosen cards are compared from the line
surface-drop-anywhere a result dropped on the ground
surface-keyboard-lost a card taken out by keyboard
surface-pictures-when-off without previews a card says its folder
surface-layout-dropped behind a file that covers
surface-card-behind-the-file beside an open file its card stays in sight
surface-ground-moves-with-a-file opening a file leaves the ground as it is
surface-next-card-hidden a view the person moved while a file is open
surface-view-not-back beside an open file its card stays in sight
surface-open-card-unmarked beside an open file its card stays in sight
surface-own-view-taken a view the person moved while a file is open
surface-moved-behind-a-file a file over the whole window moves nothing
surface-dropped-under-a-file a result dropped on the ground
surface-card-moves-the-page a card is cut off
surface-buttons-alike each button that takes a card out
surface-measured-without-width a card that is not there yet
surface-not-fitted-wider all cards are in sight
surface-view-taken-back all cards are in sight
surface-larger-than-life all cards are in sight
surface-fitted-anew-on-return a Space that is come back to is no smaller
surface-return-to-another-size a Space that is come back to is no smaller
surface-return-misses-what-came a Space that is come back to is no smaller
surface-one-card-fitted-anew a Space that is come back to is no smaller
surface-fit-leaves-some-out asked for all cards the view shows all, however far apart
surface-undo-gone-with-the-cards with no card left, undo stays as long as there is something to undo
surface-pulled-card-shrinks the corner makes every kind of card
surface-worded-file-without-its-page a file with pages shows its page
surface-mail-as-its-scan a mail saved as a file is called
surface-saved-mail-called-by-its-file a mail saved as a file is called
surface-changed-unsaid a file changed since it was read says so in words, also aloud
surface-one-picture-measures-all a picture that arrives measures its own card
surface-larger-and-blurred a card made much wider
surface-blank-while-larger a card made much wider
surface-new-card-on-another a new card never lies on another
surface-arranged-apart arranged, no card lies on another
surface-order-unsaved arranged, no card lies on another
surface-small-far-away far away the names grow
surface-cut-without-a-sign words that do not fit on a card
surface-says-its-kind-only a file without pages is shown by its words
surface-table-as-text without previews a card says its folder
surface-words-not-shown a file without pages is shown by its words
surface-frame-marks-text a frame pulled over an open file
surface-frame-misses the chosen cards move together
surface-ground-not-pushed with Ctrl the ground is pushed
surface-size-forgotten the corner makes every kind of card
surface-found-card-wears-another-sign a card just looked for is pointed out
made-day-unsaid a card from an assistant says its day
made-undated-otherwise one without a day looks like those beside it
made-empty-file-cut an empty file has room for its name
made-name-of-the-file-lost a card from an assistant says its day
made-day-not-aloud its day and its file are said aloud too
made-name-said-twice its day and its file are said aloud too
made-old-heading-stays under another heading the card says the year
made-arranged-as-any arranged, such a Space goes by its days again
made-cards-grow-with-pictures a page or photo on such a card gets no higher
made-note-without-room a name with no room at this distance
made-hand-overruled the height a hand gave such a card stays
surface-flies-with-others cards somebody else moved stand
surface-taken-back-at-once cards somebody else moved stand
made-taken-out-of-the-hand a card in the hand stays there
made-ground-goes-from-under-the-hand a card in the hand stays there
made-new-card-pulls-the-ground a card in the hand stays there
made-let-go-of-where-it-was a card in the hand stays there
made-hands-height-lost-when-arranged the height a hand gave such a card stays
made-says-it-twice what an assistant says of a file stands for its first words
surface-farthest-first pictures are drawn two at a time
surface-view-left-open pictures are drawn two at a time
surface-page-as-high-as-a-photo one rule for the height
surface-photo-cut-by-itself one rule for the height
surface-old-height-is-a-hands a height saved by an older version
surface-only-wider the corner makes every kind of card
surface-wider-is-higher-too the corner makes every kind of card
surface-higher-than-there-is the corner makes every kind of card
surface-place-of-no-such-page a kept place of no such page
surface-slow-page-given-up a page that only took too long
surface-slow-page-asked-for-ever a page that only took too long
surface-kept-place-found-anew what is known of its page makes a card its size at once
surface-place-without-marks what is known of its page makes a card its size at once
surface-found-place-forgotten kept from a search, a card shows the found part
surface-found-page-one kept from a search, a card shows the found part
surface-page-last-read the page last read on does not change
surface-view-asked-after-each-picture where the view can show no more
surface-lone-name-fades a card with nothing but its name
surface-picture-cut-for-room with less room below it a picture
CASES
 side_by_side JSR_TIES_PLANT ties.cjs <<'CASES'
ties-moved-onto-others cards that go to another Space
ties-moved-by-stored-heights cards that go to another Space
ties-frame-runs-over-others a card beside one of a group
ties-frame-never-grows a card beside one of a group
ties-moved-into-a-frame cards that go to another Space
ties-half-typed-untold a heading and a link’s word are told
ties-dot-stays-behind the dot to link with goes with its card
ties-arranged-as-made arranged, groups keep the order they lie in
ties-read-as-chosen cards are read group by group
ties-read-past-the-groups cards are read group by group
made-frame-under-a-card laid out while some files are away
made-kept-higher-than-it-stood laid out while some files are away
ties-frame-too-small a group is a frame around its cards
ties-card-stays-out a card let go in a frame
ties-card-never-leaves a card let go in a frame
ties-leaves-at-once a card moved a little
ties-whole-group-swallowed a group carried whole
ties-aim-stays a move that is broken off
ties-group-over-others cards that lie among others
ties-group-without-asking a new group asks for its name
ties-name-on-escape a new group asks for its name
ties-group-half-moved a group is moved by its head
ties-group-not-put-back a group is moved by its head
ties-ends-shrink-from-far the ends of the lines
ties-link-to-itself a link is pulled out of the dot
ties-dot-only-at-the-edge pointing at a card shows
ties-linked-twice two cards are linked once
ties-word-lost a link takes a word
ties-arrow-always a link takes a word
ties-line-to-nothing a line to a card that is not there
ties-through-the-cards a link goes around the card between
ties-own-line-missing looked at, a passage shows the line
ties-dropped-beside-the-group a result let go in a group
ties-new-card-under-a-loose-one a new card goes below those of its group
ties-card-beside-sent-down a new card goes below those of its group
ties-new-card-on-a-drawing a new card goes below those of its group
ties-card-pulled-off-its-drawing a new card goes below those of its group
ties-new-card-on-those-below a new card goes below those of its group
ties-group-torn-as-it-goes-down a new card goes below those of its group
ties-sorted-over-each-other new groups are laid out
ties-suggestion-looks-made new groups are laid out
ties-frame-out-of-sight a view of everything
ties-sort-for-two new groups are laid out
ties-arranged-apart arranged, the cards of a group
CASES
 side_by_side JSR_LETTER_PLANT search.cjs <<'CASES'
search-old-until-a-status files that came in while a search was on its way
days-listed-unsaid in a list by days every row
days-listed-by-none a document says its own day beside its name
days-changed-as-own in a list by days every row
missing-word-unsaid a word no file has is named
poor-fit-unsaid a word no file has is named
unread-unsaid-over-poor-results a word no file has is named
less-related-like-the-rest a word no file has is named
less-related-chosen-first in a list by days too the first result that fits
partly-asked-with-every-search which files were read only in part is said where
partly-of-another-filter which files were read only in part is said where
partly-said-before-the-end which files were read only in part is said where
partly-counted-beyond-the-filter which files were read only in part is said where
partly-over-the-button which files were read only in part is said where
partly-below-the-panel which files were read only in part is said where
partly-said-twice which files were read only in part is said where
partly-not-named-without-results which files were read only in part is said where
less-related-folded-but-chosen where an image folds away what hardly fits
less-related-folds-under-a-hand where an image folds away what hardly fits
notes-by-any-word what the person wrote in their Spaces
notes-of-the-guide what the person wrote in their Spaces
notes-behind-the-results what the person wrote in their Spaces
notes-lead-nowhere what the person wrote in their Spaces
playable-said-unreadable a video found by its name is not said to be out of reach
playable-only-opened-elsewhere a video found by its name is not said to be out of reach
new-files-not-looked-for an ordinary no-match recovery
blank-plays-under-the-feedback in the empty search field a blank plays on
blank-in-the-field-is-typed in the empty search field a blank plays on
nothing-without-a-reason an ordinary no-match recovery
nothing-though-files-wait an ordinary no-match recovery
short-path-of-another-folder the short path and the page
newer-keeps-the-keyboard who asks for the newer results
locked-on-pointing-only a file with a password and one that is not on this computer
page-begins-again while small pictures are on their way
since-text-promised the part of a file changed or gone since the last check says so
since-unsaid the part of a file changed or gone since the last check says so
since-no-check-now the part of a file changed or gone since the last check says so
cells-caption-whole-sentence the cells in a part say in a few words which they are
kept-mail-shows-folder a mail kept in a mailbox without an extension says how to find it
kept-mail-opens-by-keys a mail kept in a mailbox without an extension says how to find it
filter-day-unsaid a filter that hides everything is named
filter-unnamed a filter that hides everything is named
passing-failure-kept a small picture that failed for a passing reason
lost-image-unnamed an image that can’t be shown stands
long-name-loses-its-end a name wider than was counted
row-leaves-the-keyboard a click on a row takes the keyboard from a button on the right
row-hides-opening files matched by name show their first words
images-line-from-two images stand in one line on top when at least three
images-beyond-lost the last place of a full line
pile-reads-its-image the last place of a full line
pile-opens-by-keys the last place of a full line
play-sign-on-the-number the last place of a full line
images-left-with-question the last place of a full line
little-words-marked little words beside others stay unmarked
images-line-without-previews without previews images stand in the list
looks-behind-a-used-list the line of pictures comes on top whenever it comes
line-moves-rows-in-sight the line of pictures comes on top whenever it comes
line-takes-a-row-in-sight the line of pictures comes on top whenever it comes
line-keeps-rows-out-of-sight a picture that only the meaning of its words brings
line-misses-a-meant-one-in-a-used-list a picture that only the meaning of its words brings
line-takes-the-open-row the line of pictures comes on top whenever it comes
line-loses-the-row-being-opened the line of pictures comes on top whenever it comes
press-opens-what-slid-there a press just as the pictures come opens the row it was aimed at
press-long-after-still-counts-back a press just as the pictures come opens the row it was aimed at
slow-press-forgets-its-start a press just as the pictures come opens the row it was aimed at
press-on-nothing-opens a press just as the pictures come opens the row it was aimed at
chosen-row-pushed-out a press just as the pictures come opens the row it was aimed at
double-press-opens-what-slid-there a press just as the pictures come opens the row it was aimed at
menu-of-what-slid-there a press just as the pictures come opens the row it was aimed at
button-of-what-slid-there a press just as the pictures come opens the row it was aimed at
drag-lost-as-rows-slide a press just as the pictures come opens the row it was aimed at
press-between-rows-opens a press just as the pictures come opens the row it was aimed at
press-lost-though-nothing-slid a press just as the pictures come opens the row it was aimed at
pictures-scrolled-away-by-the-choice a press just as the pictures come opens the row it was aimed at
line-comes-under-a-held-button the line of pictures comes on top whenever it comes
line-comes-under-an-open-menu the line of pictures comes on top whenever it comes
new-line-hidden-above-the-top results by meaning start at their first one
looks-of-an-older-index pictures that look like the question
looks-told-as-found pictures that look like the question
looks-shown-twice pictures that look like the question
looks-behind-mere-meaning a picture that only the meaning of its words brings
looks-leave-the-meant-behind a picture that only the meaning of its words brings
looks-page-behind-mere-meaning a page of pictures shows those that look like the question
looks-lost-before-the-answer pictures that look like the question
refresh-stays-at-no-choice results by meaning start at their first one
refresh-forgets-an-earlier-choice results by meaning start at their first one
refresh-jumps-back-to-the-top results by meaning start at their first one
looks-alone-unexplained without a word found the pictures
looks-push-certain-images while more certain images are to come
images-jobs-without-previews without previews images stand in the list
best-not-chosen the best answer is chosen first, wherever it stands
eight-rows-forgotten eight rows stand below, the rest opens
picture-question-ignored a question for pictures gives them the whole page
left-taken-from-typing Left and Right move in the line
up-forgets-the-image Left and Right move in the line
resting-pointer-points only a moving hand points
row-button-leaves-choice only a moving hand points
every-copy-for-ever every copy is shown for one question
photo-of-one-search a picture found by its name stands there at once
pile-named-like-its-image the image that stands for all beyond keeps its name
held-file-forgotten-by-a-press while a file is held
arrows-lost-on-a-button from the buttons of a row an arrow goes on
held-file-forgotten-by-enter while a file is held
early-enter-lost Enter pressed before the rows stand counts once
early-enter-outlives-a-click an early Enter is forgotten with
kept-without-a-way a file kept by its pin is seen going to its card
image-unnamed an image is named at the image while it is chosen
foot-for-every-image an image is named at the image while it is chosen
copies-unsaid a row says that there are copies
file-in-archive-unsaid a row says that there are copies
packed-code-shown a row says that there are copies
marks-only-in-some-names a row says that there are copies
pictures-shrink-beside-a-file a row says that there are copies
tap-reads-at-once a first tap on an image shows its words
small-picture-asked-again small pictures are asked for once
small-picture-first-page small pictures are asked for once
failing-picture-never-rests a small picture that failed for a passing reason
failing-picture-given-up a small picture that failed for a passing reason
small-picture-stops-the-others a small picture that failed for a passing reason
name-gives-way-first a name wider than was counted gives up
field-undo-letter-by-letter undo in the search field goes back
field-undo-forgets-the-program undo in the search field goes back
locked-told-all-at-once a file without words says why under its row
gone-in-words-of-its-own a file that was moved or can
gone-still-opens once a file is known to be moved
gone-still-in-the-menu the menu of a file that is gone
gone-unnoticed-by-its-picture the small picture already tells
gone-told-in-other-words Open original on a file that is gone
left-out-still-read of a file whose folder was left out
small-memory-without-end the small pictures share one memory
small-memory-by-age the small pictures share one memory
small-memory-empties-a-row the small pictures share one memory
pictures-between-two-letters pictures are asked for as soon as the results stand
pictures-of-what-goes-by pictures are asked for as soon as the results stand
pictures-begin-to-wait-again pictures are asked for as soon as the results stand
part-opens-from-the-top a page opens from the part of it
empty-page-stays-empty a Word file with little on its first page
page-begins-at-its-number the small picture of an almost empty page
full-page-cut the small picture of an almost empty page
small-picture-by-ticket small pictures are asked for once
first-few-shown-alone the first few answers wait for the first dozen
first-few-in-the-next-question the first few answers to words that were typed on
first-few-lost-on-error the first few answers wait for the first dozen
folder-key-opens Ctrl.Shift.O shows the chosen file in its folder
state-sign-missing files matched by name show their first words
photo-reader-as-empty-tile photos that no program here can show stay rows with their names
photo-reader-as-fault an iPhone photo that no program here reads
lead-repeats-the-name the excerpt shows the line that adds something to the name
lead-part-repeats-the-name a quoted line of only the asked words brings what follows it
row-moves-when-chosen choosing a row or pointing at one moves no text
row-bold-when-chosen choosing a row or pointing at one moves no text
menu-without-folder the folder of a result can be reached without its row saying it
dotted-lines-shown the dotted lines of a table of contents are left out of a row
own-day-unsaid a document says its own day beside its name
own-day-said-twice a document says its own day beside its name
one-of-two-days a document says its own day beside its name
own-day-despite-the-filter in a list by days every row
own-day-as-its-name a day its name says is not said again
own-day-beside-the-photos a day its name says is not said again
own-day-beside-the-mails a day its name says is not said again
mailbox-by-its-change a mailbox in a list by days stands by a mail
unfolds-a-mail-of-any-day a mailbox found by its name unfolds
opens-at-a-mail-of-any-day a mailbox found by its name unfolds
changed-day-as-its-own a row holds no folder and no day of its own accord
day-of-another-month a row holds no folder and no day of its own accord
mail-subject-behind-pointing a saved mail is known by its subject
buttons-left-behind the buttons stay on their row
saved-mail-by-file-name a saved mail is known by its subject
saved-mail-hides-asked-name a saved mail is known by its subject
like-mails-without-day a saved mail is known by its subject
arrows-stop-short the chosen file opens wherever
tall-row-never-opens the chosen file opens wherever
unreadable-without-sign files matched by name show their first words
day-behind-little-word a mail found by its day says who sent it
places-out-of-reach every place of copied files
name-loses-its-room a narrow list keeps names and lines
folder-found-unsaid a file found by the name of a folder
found-word-cut-off the found word stays in view
lead-heading-hash the excerpt shows the line that adds something to the name
twin-folder-behind-pointing equal names in folders of equal names show the parents that differ
how-it-searched-in-sight over results the line above them is silent
crowded-by-meaning a list filled up by meaning is not too many
crowd-unsaid-beside-meaning a list filled up by meaning is not too many
sentence-after-a-dot a list filled up by meaning is not too many
narrow-hint-silent a full content pool does not redirect
empty-title-unsaid settling a retained empty result updates its own live count
row-forgets-parents equal names in folders of equal names show the parents that differ
open-twice a double click opens one original once
search-line-tells-library over results the line above them is silent
excerpt-heading-hash-shown a Word heading in a result excerpt shows without its saved hash
name-end-cut a name too long for its two lines
part-gap-unread a press on a row opens the part
part-jumps-from-the-hand the pressed row stays
part-below-the-window the pressed row stays
part-shows-other-mails the part holds the found line
partly-read-unsaid a search without a result says that some files
pictures-download-unsaid a filter that hides everything is named
part-hides-what-is-unread an unread scan shows its page
large-button-beside-the-page an unread scan shows its page
part-empty-without-words a file without words
part-kept-for-new-question a new question closes
part-comes-into-no-list a new question closes the part; the same question asked again keeps it
part-left-behind a part asked for again before it came
part-that-came-while-moving-waits a part asked for again before it came
part-that-came-is-lost a new question closes the part; the same question asked again keeps it
part-drawn-again a new question closes the part
part-lost-on-refresh a new question closes
part-two-open a press on a row opens the part
escape-clears-first Escape closes the part
move-with-reduced-motion movement: something new
move-swallows-a-busy-moment movement: something new
move-waits-for-the-last movement: something new
pictures-then-every-row eight rows stand below
more-forgotten-on-refresh a new question closes
lines-face-lost a file without a page picture
cover-all-at-once the page as it looks takes the place
cover-out-of-sight the page as it looks takes the place
cover-built-again a page once built stands in its row at once
cover-asked-for-ever a page once built stands in its row at once
cover-given-up-for-good a page once built stands in its row at once
cover-begun-while-typing no small picture is begun while somebody types
cover-before-the-opened-row an opened row has the reader first
cover-of-the-first-slide the page as it looks takes the place
part-named-file-by-words a page found by its words
excerpt-repeats-name the excerpt shows the line that adds something to the name
excerpt-forgets-folder the excerpt shows the line that adds something to the name
excerpt-number-like-word the excerpt shows the line that adds something to the name
excerpt-keeps-heading the excerpt shows the line that adds something to the name
title-said-twice a saved title is shown once
year-folder-alone a folder named only by a number also names its parent
number-inside-number a number is marked only whole
short-word-inside-word a short word is marked where a word begins
spelling-unmarked another spelling searched for a typed word is marked as the file writes it
mail-cue-dropped a line of a mailbox names its mail
mailbox-named-twice a line of a mailbox names its mail
copied-day-as-sent a mail in a big Inbox shows its subject
twins-first-line-hidden files named alike show their first line
attachment-line-loses a mail found by its attachment quotes the attachment
attachment-place-unsaid a mail found by its attachment quotes the attachment
bare-line-alone a quoted line of only the asked words brings what follows it
bare-line-twice a quoted line of only the asked words brings what follows it
meaning-replaces-touched-list a typed search gets its meaning results when typing pauses, in place, or offered once the list was touched
meaning-follows-forever a typed search gets its meaning results when typing pauses, in place, or offered once the list was touched
empty-page-pastes-status an empty page while scans wait says it once, in a sentence, and the settings count no meaning work without its download
meaning-counted-without-its-model an empty page while scans wait says it once, in a sentence, and the settings count no meaning work without its download
details-count-meaning-without-model an empty page while scans wait says it once, in a sentence, and the settings count no meaning work without its download
own-line-hidden a quoted line of only the asked words brings what follows it
onenote-called-file a OneNote section says it holds notes
mail-pinned-as-its-mailbox the pin of a mailbox’s row means the mail it was found by
mail-card-without-sender the pin of a mailbox’s row means the mail it was found by
mail-says-its-folder the pin of a mailbox’s row means the mail it was found by
mail-known-by-its-number the pin of a mailbox’s row means the mail it was found by
pst-mail-as-file a mail in an Outlook data file is called a mail, named by its own subject and sender, and kept by Outlook
pst-not-a-mailbox a mail in an Outlook data file is called a mail, named by its own subject and sender, and kept by Outlook
pst-kept-unsaid a mail in an Outlook data file is called a mail, named by its own subject and sender, and kept by Outlook
pages-called-file Pages and Numbers rows say what they hold
sheet-name-ignored a searched word that names a sheet
mail-row-file-date a mail in a big Inbox shows its subject
mail-row-says-greeting a mail in a big Inbox shows its subject
mail-row-hides-others a mail in a big Inbox shows its subject
photo-day-of-its-file a photo says when and near which town
photo-place-unsaid a photo says when and near which town
photo-stray-letters a photo says when and near which town
photo-day-shown-always a photo says when and near which town
video-of-another-moment a video stands among the images
video-without-picture a video stands among the images
video-as-unread a video stands among the images
video-like-a-photo a video stands among the images
meter-for-background nothing moves for reading in the background; only a search slower than half a second
meter-ends-with-the-words the moving line stays until the last results are here, by meaning and by look too
meter-never-ends the moving line stays until the last results are here, by meaning and by look too
meter-ends-for-an-older-search the moving line stays until the last results are here, by meaning and by look too
meter-blinks-at-meaning the moving line stays until the last results are here, by meaning and by look too
meter-left-from-the-last-search the moving line stays until the last results are here, by meaning and by look too
empty-names-a-dead-button a later settings change does not invent
mail-sender-twice a saved mail is known by its subject
found-word-out-of-sight the found word stays in sight
buttons-beside-the-words the buttons of a row take nothing from its words
same-names-whole-path folders of the same name are told apart by their nearest differing parents, the whole path on pointing
too-large-unsaid files matched by name show their first words
kept-elsewhere-unsaid a result kept in another Space says in which
copying-folds-the-results typing opens the results out of the bar
results-never-fold typing opens the results out of the bar
folded-list-in-reach typing opens the results out of the bar
folded-list-gone-for-good typing opens the results out of the bar
bar-not-given-back the bar is carried by its frame
bar-place-forgotten the bar is carried by its frame
bar-place-not-taken-up the bar is carried by its frame
results-out-of-the-window from a bar below, the results open upwards
open-error-unsaid-when-folded that a file could not be opened is said
dropped-behind-the-bar a result let go over the bar
kept-by-a-twitch a result let go over the bar
search-opens-by-itself a search opens nothing by itself
search-closes-the-file a search opens nothing by itself
row-pin-stale Keep and Open original stand on the row
compare-offers-both the menu of a result
row-menu-of-another the menu of a result
damaged-unsaid a PDF without words that cannot be drawn
pin-without-the-file Keep and Open original stand on the row
newer-covers-the-list the offer of newer results stands under the list
filter-goes-with-any-press the filter stays while its results are used
filter-open-out-of-sight the filter stays while its results are used
filter-keeps-the-window-keys the filter stays while its results are used
newer-moves-the-list a typed search gets its meaning results
image-not-dragged an image in the line is dragged onto the Space like a row
drop-also-clicks an image in the line is dragged onto the Space like a row
refresh-under-drag a refresh nobody typed waits while a result is dragged to the Space
refresh-lost-after-drop a refresh nobody typed waits while a result is dragged to the Space
typed-search-keeps-drag a refresh nobody typed waits while a result is dragged to the Space
CASES
 side_by_side JSR_LETTER_PLANT files.cjs <<'CASES'
close-forgets-the-results opening a file folds the results
ground-opens-the-results opening a file folds the results
unshown-without-a-word a file nobody can show
same-name-opened-without-its-folder a result opened in the Space takes its folder along
file-under-the-results opening a file folds the results
file-size-forgotten an open file is carried by its head
open-file-without-its-path the whole path of an open file
unshown-kind-not-opened a file nobody can show
file-too-narrow an open file is carried by its head
whole-window-carried an open file is carried by its head
file-moves-when-kept a file opened with nothing kept stands in the middle
bar-words-over-each-other where the words of the Space
chosen-words-over-each-other where the words for a chosen card do not fit
chosen-bar-stays-short the words for a chosen card come back
space-bar-unmeasured-after-choosing where the words of the Space
larger-type-not-measured where the words for a chosen card do not fit
covered-cards-play-on what plays on a card that an open file covers stops
covered-cards-in-reach in a small window an open file has all of it
properties-of-a-later-search what a Word file or a mail says about itself
properties-offered-always what a Word file or a mail says about itself
flight-page-not-as-a-page a page opened large travels
other-file-begins-at-itself another file is looked for: the one it is for
other-file-left-unfolded another file is looked for: the one it is for
other-file-found-first another file is looked for: the one it is for
mail-held-as-its-mailbox two mails of one mailbox are two
mail-compared-as-its-mailbox two mails of one mailbox are two
mail-held-without-its-name two mails of one mailbox are two
mail-card-held-as-its-mailbox two mails of one mailbox are two
flight-page-seen-twice a page opened large travels
flight-page-over-another a page opened large travels
flight-stops-for-pages a page opened large travels
CASES
 side_by_side JSR_LETTER_PLANT settings.cjs <<'CASES'
update-said-while-loading a newer version is said when it is ready
update-reread-unasked an update that reads all files again is asked for
update-failure-unsaid an update that did not work is said once
update-cut-short-unsaid an update that was cut short is said until it is finished
update-install-unsaid an installed JustSearch asks once whether to stay up to date
examples-stopped-for-good the start screen offers a few searches
assistants-unasked-after-settings the offer of an assistant that settings held back
updates-question-stays-after-the-press whether to be told of new versions is asked once
updates-hidden-comes-back a newer version put away stays so after a restart
updates-shown-after-a-no after a No the button looks once
updates-reread-unsaid a newer version says that the files are read again
update-failure-hidden-by-a-space an update that did not work is said once, with the way on
updates-failure-called-newest a look that failed is never the newest version
updates-silent-failure a weekly look without an answer is told in the settings
updates-looked-for-twice one press looks once
folder-end-cut-away the first window offers one press
long-folder-name-cut the first window offers one press
plays-on-under-the-settings what plays stops when the settings come over it
pen-over-the-player the bar with the pens stands above the line of what plays
settings-undo-a-leave-out what is left out of a folder elsewhere stays left out
settings-undo-one-everywhere what is left out everywhere elsewhere stays so
settings-undo-languages languages for scans chosen elsewhere stay
settings-choice-lost-with-a-folder a folder removed elsewhere leaves what was chosen here
settings-close-with-old-news what is changed elsewhere while a save is under way
settings-waiting-change-of-another-state a change that waits for a save says which state
folder-actions-appear what can be done with a folder stands in its menu
switch-dead-without-a-word reading while the window is closed says in sight
restart-accuses after a restart the file that was too heavy is named
copy-behind-the-settings Copy beside the line that installs a reader
news-behind-the-settings news is said over the open settings
copy-claims-it Copy beside the line that installs a reader
lacking-program-called-ready a download whose programs are missing is not called ready
lacking-program-after-download the settings name the programs to install, before the download too
refused-seal-blamed-on-the-decoder the settings name the programs to install, before the download too
picture-search-stays-on search in pictures and in recordings are turned off and on
status-hides-unread the settings say how many files cannot be searched
scan-offer-silent scans read in another language than the files are offered once
scan-offer-forgets-not-now scans read in another language than the files are offered once
meaning-offer-forgets-not-now a described search that found little mentions searching by meaning once
meaning-offer-ignores-matches a described search that found little mentions searching by meaning once
meaning-offer-typed-unseen what is typed is asked by words first
meaning-offer-silent a described search that found little mentions searching by meaning once
language-wait-unsaid pages waiting for a chosen language that is not here say so
reader-wait-unsaid scans that wait because no text reader is on this computer say what is missing
reader-offer-silent scans that wait because no text reader is on this computer say what is missing
reader-offer-forgets-not-now scans that wait because no text reader is on this computer say what is missing
reader-offer-names-tesseract-on-windows scans that wait because no text reader is on this computer say what is missing
folder-gone-silent a folder that is no longer at its saved location is said on the start screen
program-files-searched-unsaid what programs store in a home folder stays out unless a switch says otherwise
program-files-switch-ignored what programs store in a home folder stays out unless a switch says otherwise
mail-folder-by-its-path-only the folder of a mail program stands in the settings under the name it was chosen by, two of one program under their folders
mail-folders-alike the folder of a mail program stands in the settings under the name it was chosen by, two of one program under their folders
program-files-by-their-sign what programs store stands as one among the names left out in a home folder
program-mail-not-offered-later what programs store stands as one among the names left out in a home folder
program-files-count-made-up what programs store in a home folder stays out unless a switch says otherwise
program-mail-lost what programs store in a home folder stays out unless a switch says otherwise
program-mail-removed-in-vain what programs store in a home folder stays out unless a switch says otherwise
program-mail-by-its-path what programs store in a home folder stays out unless a switch says otherwise
program-files-added-from-settings a home folder added in the settings leaves out what programs store as well
folder-gone-lands-elsewhere a folder that is no longer at its saved location is said on the start screen
scheduler-alarm-always settings name downloads in plain words
download-codes-shown settings name downloads in plain words
background-offer-first-seconds the background question waits until the first reading pauses
background-offer-flickers the background question waits until the first reading pauses
summary-role-unknown a warning that opens and closes is a button
check-end-silent the end of a folder check is said once on the start screen
switch-drops-focus the background switch keeps the keyboard focus
switch-focus-not-handed the background switch keeps the keyboard focus
mail-offer-ignores-cover Thunderbird mail no chosen folder covers is offered
language-offer-silent pages waiting for a chosen language that is not here say so
language-offer-forgets-not-now pages waiting for a chosen language that is not here say so
background-offer-asks-again-after-failure when background checks cannot be turned on
background-offer-calls-refusal-on when background checks cannot be turned on
background-offer-raw-refusal when background checks cannot be turned on
closing-unsaid what the ring opens says on its line what closing the window does
chain-unsaid what the ring opens says on its line what closing the window does
background-offer-forgets-not-now with work left and no schedule, the start screen asks once
background-offer-turns-on-by-itself with work left and no schedule, the start screen asks once
background-offer-beside-schedule with work left and no schedule, the start screen asks once
meaning-empty-silent a word search that found nothing offers searching by meaning on its page
meaning-empty-while-reading a word search that found nothing offers searching by meaning on its page
meaning-empty-forgets-not-now a word search that found nothing offers searching by meaning on its page
downloads-mixed each way of searching shows only its own downloads
no-connection-unsaid a download without a connection says so
system-language-not-downloaded each way of searching shows only its own downloads
reread-unsaid after a change of scan languages the ring says scans and photos are read again
ring-late-after-downloads pages waiting for a chosen language that is not here say so in the ring
offered-language-not-first the language chosen from the start screen offer is read first
scan-offer-before-any-scan scans read in another language than the files are offered once
start-home-not-first the first window offers one press that suits most people
start-home-unexplained the first window offers one press that suits most people
examples-shown-for-other-folders the start screen offers a few searches this person's files answer, and a press types one
examples-asked-while-reading the start screen offers a few searches this person's files answer, and a press types one
examples-stop-forgotten the start screen offers a few searches this person's files answer, and a press types one
example-press-does-nothing the start screen offers a few searches this person's files answer, and a press types one
places-held-offered the first window offers one press that suits most people
progress-unsaid-in-settings how far the reading is stands above the folders
progress-photos-unnamed how far the reading is stands above the folders
progress-photos-left-unsaid how far the reading is stands above the folders
progress-long-videos-unnamed how far the reading is stands above the folders
progress-long-videos-left-unsaid how far the reading is stands above the folders
progress-listening-unnamed how far the reading is stands above the folders
progress-behind-what-is-read how far the reading is stands above the folders
progress-of-the-index-before how far the reading is stands above the folders
progress-old-count-of-pictures how far the reading is stands above the folders
progress-folder-of-the-next-check how far the reading is stands above the folders
progress-share-of-scans how far the reading is stands above the folders
progress-no-share how far the reading is stands above the folders
progress-lives-while-paused the ring shows life
progress-lives-at-each-short-check the ring shows life
progress-ring-dead the ring shows life
progress-ring-never-calm the ring shows life
progress-turns-smoothly the ring shows life
progress-old-total-in-settings a second folder added while the first is read
progress-jumps-back the number one watches never jumps back
progress-folder-silent a folder just added says at its row
progress-empty-not-checked a folder just added says at its row
progress-all-at-once a folder just added says at its row
progress-before-it-is-known a folder just added says at its row
progress-drawn-anew the line above the folders stays while a check reports
ring-always the still ring stands beside settings only while something is waiting or running
needs-silent what needs the person stands in one short line with its act
paused-start-silent with reading paused one line says so
notice-only-once-connected beside every Connect stands in sight
notice-not-read-aloud assistant controls disclose first
notice-gone-once-connected where an assistant has access
just-connected-unsaid after connecting, the tile itself says
desktop-not-told-to-restart after connecting, the tile itself says
tile-cuts-the-unusual an assistant’s tile says in a word or two
tile-pale-with-access an assistant’s tile says in a word or two
last-use-by-the-hour an assistant’s tile says when it last asked
assistant-offered-though-connected an assistant on this computer is offered once
assistant-offer-comes-back an assistant on this computer is offered once
assistant-offer-connects an assistant on this computer is offered once
assistant-offer-gone-though-failed an assistant on this computer is offered once
led-to-card-pushed-away the card that was led to stays in sight
led-to-card-pulls-back the card that was led to stays in sight
check-again-loses-the-keyboard “Check again” keeps the keyboard
notice-for-nothing where nothing can be connected
feedback-beginning-sent a beginning stands in the text itself
feedback-beginnings-pile-up a beginning stands in the text itself
feedback-lost-when-unsent feedback goes only on Send
feedback-lost-when-changed feedback goes only on Send
feedback-stuck-sending feedback goes only on Send
feedback-search-unsaid a search that did not find it can be told
feedback-seen-unasked what somebody wrote about and this version finished
feedback-done-forever what somebody wrote about and this version finished
feedback-text-replaced a search that did not find it can be told
feedback-search-denied a search that did not find it can be told
feedback-more-unseen what somebody wrote about and this version finished
feedback-keys-lost the note keeps the keyboard after Send
feedback-takes-keyboard the note keeps the keyboard after Send
feedback-hidden-by-a-page a page that could never be read
feedback-over-the-chosen the corner is measured
feedback-measured-before the corner is measured
feedback-steps-up Feedback stays where it is
feedback-bar-wanders sorting comes at the end of the bar
feedback-bar-behind-the-file sorting comes at the end of the bar
feedback-note-moves-the-bar Feedback stays where it is
feedback-sent-twice feedback goes only on Send
feedback-unsaved-on-close what was written and not sent is saved
feedback-kept-after-send what was written and not sent is saved
feedback-draft-denies-the-search a search that did not find it can be told
rule-taken-out-by-a-slip a name taken out stays in its place
rule-taken-out-unseen a name taken out stays in its place
own-rule-told-as-news a name to leave out is saved at once
rule-held-until-settings-close a name to leave out is saved at once
rule-unfit-unsaid a name to leave out is saved at once
rule-unsaved-shown a name to leave out is saved at once
download-loses-the-keyboard the question before a download has the keyboard
delete-undone-unsaid before everything is deleted
download-goes-on-unsaid before a download, the window says
background-battery-unsaid reading in the background is described as it runs
restart-hides-settings after a restart the window promises nothing
settings-open-untold after a restart the window promises nothing
reassurance-struck-through a removal held until Settings close says so
menu-of-a-line-that-is-gone the menu of a folder still does
folder-added-while-saving-lost a folder added while something is being saved
pressed-line-moves what the keyboard reaches in the settings
refusal-gone-with-the-next-save what was refused stays said
look-forgotten-on-its-way a look chosen while the one before
scans-say-null a card of a way of searching says nothing
half-typed-rule-lost a change made with the keyboard in settings leaves the focus
settings-left-by-themselves folders that change while a search stands
undo-loses-the-keyboard folders that change while a search stands
settings-shut-while-saving the settings open again while
ring-moves-the-buttons the buttons of the search bar keep
removal-said-kept a removal held until Settings close says so
forget-asks-nothing forgetting deleted files says first what goes and what stays
forget-end-unsaid forgetting deleted files says first what goes and what stays
forget-old-end-beside-the-question forgetting deleted files says first what goes and what stays
forget-offered-before-a-check there is nothing to forget before a first check
scans-read-in-what-is-missing the card of the scans names the languages
removal-said-done a removal held until Settings close says so
folder-row-no-wrap rows, the state of the reading and long names break
two-questions-at-once one line at a time under the search, in the order of use
question-while-folded one line at a time under the search, in the order of use
look-waits settings take effect at once
focus-lost-on-redraw a change made with the keyboard in settings leaves the focus
larger-skips-settings larger type reaches every part
larger-skips-the-field larger type reaches every part
more-own-marker what opens in the settings opens under its button
part-left-standing what opens in the settings opens under its button
left-out-half-said what is left out everywhere is said in a few words
left-out-said-late what is left out everywhere is said in a few words
left-out-names-kept-back what is left out everywhere is said in a few words
unread-old-answer-taken the number of files that couldn’t be read leads to them
unread-under-every-reason the number of files that couldn’t be read leads to them
unread-rest-unsaid the number of files that couldn’t be read leads to them
unread-place-lost-unsaid the number of files that couldn’t be read leads to them
unread-drawn-under-the-hand the number of files that couldn’t be read leads to them
gone-folder-over-the-edge a folder that is no longer at its saved location
unread-names-alike the number of files that couldn’t be read leads to them
unread-keyboard-lost the number of files that couldn’t be read leads to them
unread-names-left-old the number of files that couldn’t be read leads to them
command-without-copy setting the shortcut by hand opens beside its button
command-beside-its-button setting the shortcut by hand opens beside its button
part-shuts-by-itself what opens in the settings opens under its button
help-loses-the-keyboard the help stands among the settings
settings-where-none-can-be the help stands among the settings
one-page-button-of-its-own what can be pressed in the settings has one look
offer-over-asked-photos a described search that found little mentions
offer-over-alike-pictures a described search that found little mentions
offer-over-a-photo-of-that-day a described search that found little mentions
offer-counts-little-words a described search that found little mentions
delete-among-the-daily deleting stands apart from what one uses every day
frame-before-the-keyboard a frame shows where the keyboard is only once it is used
frame-never a frame shows where the keyboard is only once it is used
first-start-promise-hidden the first window offers one press that suits most people, the home folder, says on pointing what it holds, and keeps the promise in one quiet line
cause-unsaid a failed check names its known cause in a few words with the step that helps; an unknown one keeps the general line
removal-sent-at-once settings take effect at once
held-lost-on-close settings take effect at once
queued-change-lost settings take effect at once
first-start-sentence the first window offers one press that suits most people, the home folder, says on pointing what it holds, and keeps the promise in one quiet line
notice-toast-again what needs the person stands in one short line with its act
background-cost-unsaid reading while the window is closed says in sight
news-under-the-settings news is said over the open settings
pack-need-on-the-card that language packs need Tesseract is said where packs are chosen
meaning-offered-though-here what is typed is asked by words first
reader-need-unsaid that language packs need Tesseract is said where packs are chosen
pack-counts-as-reader that language packs need Tesseract is said where packs are chosen
pack-offered-without-its-program that language packs need Tesseract is said where packs are chosen
pack-need-unsaid that language packs need Tesseract is said where packs are chosen
picture-search-off-unsaid search in pictures and in recordings are turned off and on
folder-word-undescribed a folder says how it is under its name
half-typed-lost a change made with the keyboard in settings leaves the focus
folders-drawn-anew-without-the-keyboard a change made with the keyboard in settings leaves the focus
unread-list-empty-at-first the number of files that couldn’t be read leads to them
shortcut-switch-where-none-works the keyboard shortcut has a switch only where one press sets it
keys-only-on-asking the help stands among the settings
switch-named-twice each switch of the settings says by its name
space-keys-under-the-settings the settings are a place in the window
typing-leaves-the-settings-open the settings are a place in the window
gear-only-opens the settings are a place in the window
space-keys-behind-the-settings the settings are a place in the window
back-goes-behind-the-settings the settings are a place in the window
bar-leads-nowhere the settings are a place in the window
result-keys-under-the-settings the settings are a place in the window
squares-hide-what-failed each square stands for the same share of the files
squares-the-few-unseen each square stands for the same share of the files
squares-all-read-too-early each square stands for the same share of the files
squares-read-before-any-is each square stands for the same share of the files
folders-pull-the-ways-apart of many folders the first are seen
squares-names-as-read each square stands for the same share of the files
squares-for-good each square stands for the same share of the files
folders-hidden-in-need of many folders the first are seen
folders-hidden-when-touched of many folders the first are seen
folders-hidden-for-one-line of many folders the first are seen
example-found-though-off each way of searching shows its example
example-stays-behind-the-offer each way of searching shows its example
example-types-on-behind each way of searching shows its example
recordings-said-lost each way of searching shows its example
press-between-cards-leaves a press on the ground beside the cards leaves the settings
press-pulled-leaves a press on the ground beside the cards leaves the settings
press-does-two-things a press on the ground beside the cards leaves the settings
press-loses-half-typed a press on the ground beside the cards leaves the settings
shortcut-help-left-open setting the shortcut by hand opens beside its button
examples-over-the-head what the keyboard reaches in the settings
feedback-over-the-cards what the keyboard reaches in the settings
offered-download-unasked a download offered elsewhere opens its card with the question
CASES
 side_by_side JSR_LETTER_PLANT waiting.cjs <<'CASES'
waiting-stands-until-a-status it goes on by itself while everything stands still
waiting-failed-asks-at-once when everything is read and still nothing fits it says that
waiting-short-run-hears a file not read yet says so in its row, when it is its
waiting-time-while-paused paused and on the battery it says why nothing goes on,
waiting-pause-throws-away no time is told before it is known, nor while everything is
waiting-rebuild-tells-a-time no time is told before it is known, nor while everything is
waiting-for-no-decoder a recording nobody heard yet has the sign too
waiting-for-no-model a recording nobody heard yet has the sign too
waiting-rebuild-lists-kinds no time is told before it is known, nor while everything is
waiting-rebuild-hides-what-waits a recording nobody heard yet has the sign too
waiting-second-press-opens-again the ring opens one pop-up: what can be found, when the rest
waiting-redrawn-under-the-hand while it stands open its numbers change, its buttons stay
waiting-stays-when-done while it stands open its numbers change, its buttons stay
waiting-time-too-exact the times are as rough as they are known, and change only
waiting-language-unsaid scans that need a download or a reader say so in it, with
waiting-time-to-and-fro the times are as rough as they are known, and change only
waiting-battery-does-nothing paused and on the battery it says why nothing goes on,
waiting-ready-too-early only the kinds a person has are named, and none is called
waiting-closing-unsaid the ring opens one pop-up: what can be found, when the rest
waiting-download-not-in-the-ring a download stands in the ring’s pop-up before what it is
waiting-kind-nobody-has only the kinds a person has are named, and none is called
waiting-asks-all-at-once when everything is read and still nothing fits it says that
waiting-kind-before-its-download a download stands in the ring’s pop-up before what it is
waiting-same-search-each-minute it asks quietly once something new was read, at most once a
waiting-failed-search-counts when everything is read and still nothing fits it says that
waiting-nothing-found-silent when everything is read and still nothing fits it says that
waiting-found-twice it asks quietly once something new was read, at most once a
waiting-dropped-with-half-an-answer a search of which one word was in no file goes on asking
waiting-half-an-answer-found a search of which one word was in no file goes on asking
waiting-failed-kind-gets-a-time-soon a kind whose program failed is read later
waiting-everything-without-a-kind a kind whose program failed is read later
waiting-no-total-without-meaning the ring opens one pop-up: what can be found, when the rest
waiting-page-cut-off the page without results says when that is ready
waiting-offers-what-is-read a recording nobody heard yet has the sign too
waiting-recording-has-no-sign a recording nobody heard yet has the sign too
waiting-recording-waits-as-a-file a recording nobody heard yet has the sign too
waiting-asks-a-broken-reader a recording nobody heard yet has the sign too
waiting-sign-out-of-reach the sign of the open row is reached with the keyboard
waiting-choice-lost-by-reading a row that was read meanwhile stays the chosen one
waiting-read-while-recordings-wait when everything is read and still nothing fits it says that
waiting-two-full-stops no German sentence ends with a time
waiting-uncounted-called-ready recordings and pictures wait until the run has done them
waiting-done-still-later recordings and pictures wait until the run has done them
waiting-promise-unsaid the page without results offers it too
waiting-page-time-stands-still the page without results says when that is ready
waiting-press-goes-through a press that closes a pop-up over the results
waiting-found-moves-the-search it asks quietly once something new was read, at most once a
waiting-taken-back-asks-on a search that nothing fits can ask again by itself: what is
waiting-again-though-found when everything is read and still nothing fits it says that
waiting-sign-forgets-its-turn a file not read yet says so in its row, when it is its
waiting-next-asks-again a file not read yet says so in its row, when it is its
waiting-gap-tells-one-of-two a search that nothing fits can ask again by itself: what is
waiting-again-without-the-filter it asks quietly once something new was read, at most once a
waiting-list-stays-old once it was read the list with it is asked anew, but never
waiting-scan-as-a-file a file not read yet says so in its row, when it is its
waiting-list-anew-while-typing once it was read the list with it is asked anew, but never
waiting-lost-with-the-list once it was read the list with it is asked anew, but never
waiting-no-total-for-what-may-come a folder of texts after everything was read
waiting-soon-for-what-may-come a check that has nothing left to read promises no time
waiting-settings-say-otherwise the settings say the same rows as the pop-up
waiting-settings-list-what-is-ready the settings say the same rows as the pop-up
waiting-page-silent-while-paused the page without results and the pop-up above a list say
waiting-page-offers-what-cannot-come the page without results and the pop-up above a list say
waiting-no-way-to-stop a download stands in the ring’s pop-up before what it is
waiting-sign-opens-the-file a file not read yet says so in its row, when it is its
waiting-stop-when-it-cannot a download stands in the ring’s pop-up before what it is
CASES
 side_by_side JSR_LETTER_PLANT language.cjs <<'CASES'
language-sentence-unwrapped in another language nothing of the settings
language-tip-unwrapped in another language nothing of the settings
language-told-raw in another language nothing of the settings
language-reason-raw in another language nothing of the settings
language-search-unwrapped in another language nothing of the search
language-file-unwrapped in another language nothing of the search
language-space-unwrapped in another language nothing of the search
language-menu-unwrapped in another language nothing of the search
language-trouble-raw in another language nothing of the search
language-other-function no text of the scripts is said
language-number-as-before German puts numbers
language-short-sentence-first German puts numbers
language-name-inside-raw in another language nothing of the settings
language-german-missing every sentence of the window
language-german-unused every sentence of the window
language-german-says-du German says Sie to the person
language-value-lost every sentence of the window
language-form-missing every sentence of the window
language-native-changed a sentence of the native side
language-key-in-english German puts numbers
language-key-aloud-in-german German puts numbers
language-held-lost what is held until the settings close
language-typed-lost words typed for a rule
language-typed-redrawn words typed for a rule
language-rule-saved-unheard words typed for a rule
language-comes-by-itself another language is saved
language-for-nothing another language is saved
language-settings-opened come again in another language
language-called-a-restart come again in another language
CASES
 side_by_side JSR_LETTER_PLANT window.cjs <<'CASES'
words-joined-by-dots no words in the window are joined by a middle dot
sign-without-name every button without words has a name
open-window-never-asks a window left open in view asks the desk each minute
hidden-window-asks a window left open in view asks the desk each minute
open-window-comes-back a window left open in view asks the desk each minute
back-not-said coming back to the window asks the desk to look at the folders again
ring-turns-for-nobody the ring stands still while another window
ring-stays-still the ring stands still while another window
tab-leaves-page Tab past the last control comes back to the search field
first-start-tab-lost Tab past the last control comes back to the search field
dialog-tab-leaves in an open dialog Tab past the last control comes back to its first
space-undo-key-lost Ctrl.Z takes back typing in a text field
typing-not-taken-back Ctrl.Z takes back typing in a text field
tip-unspoken an explanation is the element’s accessible description too
tip-placed-from-dialog-corner a tooltip inside a dialog stands beside its item
panel-keeps-transform a tooltip inside a dialog stands beside its item
summary-browser-frame a disclosure, a list and a text field show the same green focus frame
tip-words-left-behind an explanation is the element’s accessible description too
tip-for-resting-pointer the tooltip shows only after the mouse itself moved, not for a row that slides under a resting pointer, and goes when a key is typed
tip-on-given-focus focus set by the window itself, as on the first start, shows no tooltip; focus moved with the keyboard does
help-names-dead-key Help says only what one can type and the keys, and every key it names is one the window answers
heard-under-no-known-name the parts of the page hear only what the native side says
state-step-nobody-comes-to the parts of the page hear only what the native side says
page-painted-without-a-folder the parts of the page hear only what the native side says
examples-over-what-is-kept the searches to try stand under the field of the start page only
space-not-there-at-start with nothing typed and nothing kept the field stands alone
shown-before-it-is-known with nothing typed and nothing kept the field stands alone
escape-keeps-the-file Escape goes one step out at a time
escape-stuck-with-the-words a file opened from a search and closed again
tip-stays-when-pressed a tooltip goes when its thing is pressed
list-scrolls-sideways the list of results scrolls up and down only
letters-lost-over-the-space letters typed over the Space go to the search field
file-under-the-bar wherever bar and file are put
bar-over-the-text wherever bar and file are put
back-forgets-the-fold a way back knows whether the results were open
escape-only-from-the-field Escape goes one step out
all-of-settings-marked Ctrl.A marks the words
whole-window-marked Ctrl.A marks the words
window-keys-dead the keys of every window
step-per-letter a search counts as one step
canvas-said a person sees and hears Space, never Canvas
tip-after-a-key-that-moves-nothing focus set by the window itself
tip-during-drag no tip shows while a result is dragged to the Space
tip-stays-at-drag no tip shows while a result is dragged to the Space
file-not-in-the-page every script and style on the disk
file-not-served every script and style on the disk
one-name-twice no two scripts of the window
dark-by-choice-only every colour of the window stands once
dark-against-the-choice every colour of the window stands once
dark-needs-a-new-browser every colour of the window stands once
dark-decided-twice every colour of the window stands once
larger-keeps-old-heights cards are measured anew
CASES
fi
# A release build remains independent of GTK development files.
if command -v pkg-config >/dev/null 2>&1 && pkg-config --exists gtk+-3.0 webkit2gtk-4.1; then
 # Built once, then each fault in a process of its own, some of them side by side.
 python3 -I -B tools/checks.py built jsr --features letter,planted --bin letter <<'CASES' || exit 1
guide-opens-again guide::tests::it_opens_by_itself_only_where_nothing_was_ever_chosen_or_kept
guide-first-start-undone shelf::lay::tests::a_first_start_is_no_step_to_take_back
language-dialog-in-english view::what_is_said_outside_of_the_page_is_said_line_by_line_and_a_path_stays
language-examples-as-in-english examples::tests::english_papers_get_english_examples_and_a_library_without_answers_gets_none
guide-german-gets-the-english-one guide::tests::a_guide_that_lies_there_keeps_its_language_whatever_the_window_speaks
guide-keeps-the-name-of-the-other shelf::lay::tests::started_over_in_another_language_it_has_its_name_unless_the_person_gave_one
shelf-guide-left-out shelf::lay::tests::no_choice_of_folders_leaves_the_guide_out
shelf-guide-doubles-a-card shelf::lay::tests::a_card_taken_out_and_still_open_is_the_same_card_when_the_guide_starts_over
shelf-guide-asked-starts-over shelf::lay::tests::asked_for_in_help_a_guide_that_is_there_stays_as_it_is
shelf-guide-takes-any-file shelf::lay::tests::own_files_and_those_of_the_guide_are_never_kept_beside_each_other
desktop-documents-without-pages clues::tests::documents_and_sheets_hold_what_apple_programs_write
desktop-slides-without-odp clues::tests::presentation_kind_includes_odp_and_the_separate_word_survives
desktop-forgets-the-space clues::tests::a_space_is_searched_by_what_the_shelf_says_and_never_as_everything
space-mailbox-by-its-name search::tests::a_mailbox_found_by_its_name_in_a_space_shows_the_mails_kept_of_it
space-search-among-all-cards shelf::tests::a_search_in_a_space_is_told_its_files_and_mails_and_nothing_of_what_is_left_out
desktop-forgets-exclusion clues::tests::presentation_kind_includes_odp_and_the_separate_word_survives
desktop-forgets-local-days clues::tests::local_labels_and_instants_are_paired_even_for_open_ended_ranges
desktop-overdraws-scans preview::paper::tests::a_page_is_drawn_no_finer_than_it_is_seen
desktop-passing-blamed preview::refused_reader_tests::a_reader_that_cannot_start_is_told_apart_from_a_page_without_preview
desktop-unstarted-reader-for-good views::tests::what_is_no_fault_of_the_file_can_be_tried_again
desktop-hides-refused-reader preview::refused_reader_tests::a_reader_that_cannot_start_is_told_apart_from_a_page_without_preview
desktop-hides-missing-photo-reader preview::refused_reader_tests::a_photo_no_program_here_reads_says_so_and_blames_neither_reader_nor_file
desktop-recording-passed-over opening::tests::a_recording_says_that_nobody_heard_it_yet
desktop-recording-not-unheard opening::tests::a_recording_says_that_nobody_heard_it_yet
desktop-photo-reader-unnamed opening::tests::a_photo_no_program_here_reads_is_told_apart_from_failed_pages
desktop-named-picture-only-meant search::tests::a_picture_counts_as_only_meant_where_nothing_else_finds_it_and_looks_are_on
desktop-meant-without-the-model search::tests::a_picture_counts_as_only_meant_where_nothing_else_finds_it_and_looks_are_on
desktop-looks-outlive-off search::tests::a_question_known_before_is_not_answered_by_looks_once_they_are_off
desktop-meaning-before-pictures search::tests::pictures_that_come_in_time_are_shown_before_the_search_by_meaning_begins
desktop-meaning-waits-for-pictures search::tests::pictures_that_come_in_time_are_shown_before_the_search_by_meaning_begins
desktop-over-before-pictures search::tests::a_search_is_over_only_when_neither_meaning_nor_pictures_can_follow
desktop-picture-question-unnoticed search::tests::a_question_or_a_chosen_type_can_ask_for_pictures
desktop-unheard-only-shown original::tests::what_was_not_looked_at_or_heard_yet_is_played_all_the_same
desktop-video-shows-first-frame shelf::tests::a_video_keeps_the_moment_it_was_found_by_until_it_is_another_file
desktop-opening-shows-hidden opening::tests::the_first_visible_words_speak_for_a_file_and_hidden_ones_never_do
desktop-day-from-hidden-text opening::tests::a_line_with_hidden_words_says_no_day
desktop-long-file-undated search::tests::a_row_says_the_same_day_in_every_list_also_of_a_file_too_long_to_read
desktop-unfolded-mail-of-any-day reading::mail_tests::a_mailbox_under_a_filter_by_days_unfolds_its_newest_mail_of_those
desktop-first-mail-of-any-day search::tests::a_row_says_the_same_day_in_every_list_also_of_a_file_too_long_to_read
desktop-opening-borrows-record opening::tests::opening_words_belong_to_the_listed_file
desktop-another-file-played original::tests::what_was_put_in_the_place_of_a_video_is_not_played
desktop-two-play-at-once play::tests::what_begins_to_play_ends_what_played
desktop-open-keeps-pending original::tests::only_the_last_choice_survives_a_busy_worker
shelf-found-moment-forgotten shelf::tests::a_kept_video_begins_at_its_found_moment_also_after_a_restart
shelf-hands-out-closed shelf::tests::a_handle_answers_only_while_its_file_may_be_shown
shelf-lost-is-any-file shelf::tests::a_handle_answers_only_while_its_file_may_be_shown
desktop-slow-page-for-ever views::patience::tests::what_took_too_long_is_tried_twice_more_with_more_time
desktop-slow-page-unseen views::patience::tests::a_slow_page_nobody_looks_at_is_left_alone
desktop-slow-page-called-broken views::wire::tests::a_page_that_took_too_long_can_be_asked_for_again
shelf-opened-file-waits shelf::tests::what_a_person_opens_is_looked_at_before_all_the_kept_files
shelf-index-opened-for-each-file shelf::round::tests::all_files_of_one_round_are_looked_up_in_one_opened_index
shelf-newer-asked-for-each-file shelf::moved::tests::whole::a_newer_program_is_asked_for_once_a_round_and_a_choice_at_every_card
shelf-newer-program-unseen shelf::moved::tests::whole::a_newer_program_is_asked_for_once_a_round_and_a_choice_at_every_card
choices-during-a-deletion shelf::moved::tests::whole::a_newer_program_is_asked_for_once_a_round_and_a_choice_at_every_card
shelf-round-of-an-old-index shelf::round::tests::all_files_of_one_round_are_looked_up_in_one_opened_index
shelf-shows-left-out shelf::tests::a_kept_file_follows_its_folder_through_every_change_but_leaving_it_out
shelf-ignores-the-disk shelf::tests::contents_the_index_has_not_read_wait_and_are_never_the_old_ones
shelf-readings-look-alike shelf::tests::another_reading_of_the_same_file_has_another_name_and_the_page_is_told_it
shelf-change-unsaid shelf::tests::only_other_contents_are_a_change_never_another_reading_or_a_new_date
shelf-away-is-gone shelf::tests::a_missing_file_and_a_missing_drive_are_told_apart
shelf-follows-a-linked-folder shelf::tests::a_missing_file_and_a_missing_drive_are_told_apart
shelf-saves-left-out shelf::tests::a_left_out_file_tells_the_page_nothing_about_itself
shelf-forgets-a-moved-folder shelf::tests::a_kept_file_follows_its_folder_through_every_change_but_leaving_it_out
shelf-asks-a-dead-drive-again shelf::tests::a_drive_that_never_answers_is_away_and_holds_up_no_other
shelf-gives-up-to-the-other-window shelf::tests::a_second_window_adds_to_the_first_and_loses_nothing
shelf-keeps-later shelf::tests::what_a_person_did_is_written_at_once_and_reading_on_with_a_rest
shelf-looks-before-it-saves shelf::tests::what_a_person_did_is_written_at_once_and_reading_on_with_a_rest
shelf-closes-while-saving shelf::tests::closing_waits_for_the_save_that_is_under_way
shelf-failed-save-forgotten shelf::tests::closing_tries_a_failed_save_again
shelf-video-of-no-moment shelf::tests::a_video_keeps_the_moment_it_was_found_by_until_it_is_another_file
shelf-video-of-no-time shelf::tests::only_other_contents_are_a_change_never_another_reading_or_a_new_date
shelf-saves-before-looking shelf::tests::a_folder_left_out_meanwhile_is_neither_saved_nor_told
shelf-tells-before-looking shelf::tests::a_folder_left_out_meanwhile_is_neither_saved_nor_told
shelf-half-done shelf::ties::tests::nothing_wrong_or_only_half_is_ever_done
shelf-half-typed-lost shelf::tests::a_name_half_typed_counts_when_the_window_closes_and_only_then
shelf-changed-stays-the-assistants shelf::two::what_an_assistant_put_together_is_laid_out_once_and_the_persons_after_their_first_change
spaces-correction-into-the-persons shelf::two::a_correction_at_the_same_moment_leaves_the_persons_change_whole_and_stands_beside_it
made-with-new-numbers shelf::two::a_correction_at_the_same_moment_leaves_the_persons_change_whole_and_stands_beside_it
spaces-copy-with-old-numbers shelf::two::a_correction_at_the_same_moment_leaves_the_persons_change_whole_and_stands_beside_it
spaces-step-back-gives-all-away shelf::two::a_space_with_anything_of_the_persons_in_it_is_theirs_whichever_window_steps_back
spaces-taken-back-comes-again shelf::two::a_space_with_anything_of_the_persons_in_it_is_theirs_whichever_window_steps_back
spaces-turn-taken-back shelf::two::a_correction_at_the_same_moment_leaves_the_persons_change_whole_and_stands_beside_it
shelf-passage-beside-its-group shelf::ties::tests::a_passage_joins_the_group_of_its_file_in_the_same_step
topics-common-words-count shelf::topics::tests::a_word_that_many_cards_have_joins_none
topics-pairs-by-chance shelf::topics::tests::two_cards_alone_have_to_be_more_alike_than_several
topics-called-by-a-button shelf::topics::tests::no_group_is_called_as_a_button_is
topics-by-one-word shelf::topics::tests::one_or_two_words_in_common_are_no_topic
topics-by-little-words shelf::topics::tests::little_words_bring_no_cards_together_and_name_no_group
topics-by-ordinary-words shelf::topics::tests::a_language_the_program_knows_no_little_words_of_is_no_topic
shelf-ties-told shelf::ties::tests::a_left_out_card_takes_its_lines_and_words_along_and_brings_them_back
shelf-undo-loses-moved-cards shelf::two::a_step_back_leaves_moved_cards_where_they_are_when_their_old_space_is_gone
shelf-code-as-running-text shelf::about::tests::a_note_is_shown_as_it_goes_on_and_a_program_line_by_line
shelf-note-without-its-lists shelf::about::tests::a_note_is_shown_as_it_goes_on_and_a_program_line_by_line
shelf-note-with-its-signs shelf::about::tests::a_note_is_shown_as_it_goes_on_and_a_program_line_by_line
shelf-title-cut-at-its-line shelf::about::tests::a_card_says_the_title_and_the_first_sentences_of_its_file
shelf-place-of-old-words shelf::tests::a_card_shows_its_place_again_only_in_the_contents_it_was_seen_in
shelf-hidden-as-taken-out shelf::two::what_was_last_done_to_a_card_outlasts_its_folder_being_left_out_for_a_while
shelf-space-gone-with-what-is-left-out shelf::two::a_space_stays_whose_left_out_cards_the_other_window_could_not_see
shelf-hidden-back-in-its-old-group shelf::two::a_window_that_looks_later_leaves_a_card_in_the_group_the_other_one_gave_it
shelf-hidden-back-in-its-old-group shelf::two::turns::whatever_is_done_now_here_and_now_there_is_as_if_one_window_had_done_it
shelf-left-out-name-taken-in shelf::two::a_name_taken_in_from_a_folder_left_out_since_goes_from_the_disk
shelf-mail-is-its-mailbox shelf::mail::tests::a_kept_mail_is_never_its_mailbox_or_the_mail_at_its_old_place
shelf-mail-waits-for-its-mailbox shelf::mail::tests::a_kept_mail_is_never_its_mailbox_or_the_mail_at_its_old_place
shelf-mail-known-as-of-old shelf::mail::tests::a_mail_found_again_is_known_as_it_is_now_and_looking_saves_nothing
shelf-lost-mail-is-its-mailbox shelf::mail::tests::a_mail_asked_for_that_is_not_there_is_not_its_mailbox_and_is_not_kept
shelf-mail-called-by-its-number shelf::mail::tests::two_mails_of_one_mailbox_are_two_cards_and_taking_one_out_leaves_the_other
shelf-quote-mends-a-card shelf::mend::tests::words_taken_out_of_a_file_are_never_the_file_of_a_lost_card
shelf-found-never shelf::moved::tests::whole::a_renamed_folder_is_offered_once_the_check_has_ended_and_its_cards_go_on_there
shelf-found-check-the-wrong-way-round shelf::moved::tests::whole::a_renamed_folder_is_offered_once_the_check_has_ended_and_its_cards_go_on_there
shelf-found-during-a-check shelf::moved::tests::nothing_is_looked_for_while_a_check_goes_on_or_no_card_is_lost
shelf-lost-file-waits shelf::moved::tests::a_file_that_was_just_lost_asks_for_one_check
shelf-found-stays-offered shelf::moved::tests::an_offer_ends_with_the_index_it_came_from
shelf-found-by-an-old-index shelf::moved::tests::whole::the_index_is_passed_once_for_the_same_lost_cards
shelf-found-by-an-old-index shelf::moved::tests::whole::what_was_offered_is_taken_only_if_it_is_still_so
shelf-ignores-the-disk shelf::moved::tests::whole::what_was_offered_is_taken_only_if_it_is_still_so
shelf-found-other-window-unheard shelf::moved::tests::whole::a_card_the_other_window_took_out_just_now_does_not_come_back
shelf-found-old-contents-kept shelf::moved::tests::a_card_that_got_another_file_is_no_longer_known_by_the_old_one
shelf-found-in-the-trash shelf::moved::tests::nothing_in_the_trash_is_offered
shelf-found-empty-file shelf::moved::tests::an_empty_file_is_never_offered
shelf-found-while-still-listed shelf::moved::tests::nothing_is_offered_while_the_old_place_is_still_listed
shelf-found-before-all-is-read shelf::moved::tests::nothing_is_offered_before_each_file_that_can_be_it_is_read
shelf-found-other-contents shelf::moved::tests::a_place_whose_file_is_another_one_by_now_is_not_offered
shelf-found-elsewhere-while-away shelf::moved::tests::a_place_left_out_or_empty_or_away_is_not_offered
shelf-found-one-of-several shelf::moved::tests::of_several_places_only_the_one_that_is_meant_is_offered
shelf-found-onto-another-card shelf::moved::tests::a_file_this_space_has_a_card_of_is_not_offered
shelf-found-for-two-cards shelf::moved::tests::of_two_lost_cards_of_the_same_contents_each_file_is_offered_to_one
shelf-found-earlier-unsaid shelf::moved::tests::a_card_whose_file_changed_goes_on_with_the_newest_and_says_what_is_earlier
shelf-found-change-forgotten shelf::moved::tests::that_a_file_changed_is_known_after_a_restart
shelf-found-another-mail shelf::moved::tests::a_mail_is_found_in_its_mailbox_at_another_place
shelf-found-is-no-step shelf::moved::tests::all_that_is_taken_is_one_step_and_each_card_stays_what_it_was
shelf-found-over-what-was-done shelf::moved::tests::a_card_that_was_changed_or_taken_out_meanwhile_is_left_alone
shelf-found-gone-stays-offered shelf::moved::tests::whole::what_was_offered_is_taken_only_if_it_is_still_so
shelf-mends-by-name shelf::mend::tests::only_contents_known_to_be_the_same_mend_a_card_never_a_name
shelf-undo-leaves-the-mended-place shelf::mend::tests::a_kept_file_with_the_same_contents_mends_the_card_and_all_that_hangs_on_it
shelf-undo-brings-what-was-taken-out shelf::two::a_mended_card_stays_mended_in_both_windows_and_a_step_back_undoes_only_that
shelf-old-file-under-a-mended-card shelf::two::a_mended_card_stays_mended_in_both_windows_and_a_step_back_undoes_only_that
shelf-undo-doubles-the-space shelf::two::a_removed_space_that_was_here_again_comes_back_once_with_all_that_was_in_it
shelf-chosen-again-waits-for-the-window shelf::two::a_card_chosen_again_is_looked_at_without_anybody_going_to_the_window
shelf-undo-leaves-the-drawing shelf::drawn::tests::what_is_drawn_is_kept_told_and_taken_back_one_act_at_a_time
shelf-drawing-on-no-card shelf::drawn::tests::a_file_kept_anew_begins_without_what_was_on_its_card
shelf-one-act-in-pieces shelf::drawn::tests::what_was_moved_in_several_messages_goes_back_in_one_step
shelf-strokes-end-the-steps shelf::drawn::tests::a_page_of_notes_does_not_end_the_way_back_to_what_was_done_before_it
shelf-mending-loses-the-note shelf::mend::tests::what_an_assistant_said_stays_on_a_card_whose_file_is_kept_again
shelf-makes-room-for-no-card shelf::mend::tests::nothing_makes_room_for_a_card_that_is_there_already
shelf-mending-loses-the-drawing shelf::mend::tests::what_was_drawn_on_a_lost_card_is_on_it_when_its_file_is_found_again
shelf-words-with-the-drawing shelf::drawn::tests::drawings_go_where_their_card_goes_and_never_into_another_one
shelf-chosen-again-without-the-drawing shelf::drawn::tests::a_card_that_was_left_out_for_a_while_has_what_both_windows_drew
shelf-twin-takes-a-card shelf::two::a_card_still_to_come_is_no_twin_of_the_one_before_it
shelf-back-beside-its-group shelf::two::a_card_that_comes_back_stands_with_its_group_in_the_space_the_other_window_took_it_to
shelf-group-left-behind shelf::ties::tests::what_goes_to_another_space_together_stays_together
shelf-number-again shelf::ties::tests::numbers_given_here_are_never_given_twice
shelf-card-says-its-name-again shelf::about::tests::a_card_never_says_its_name_again
shelf-mail-says-what-it-quotes shelf::about::tests::a_saved_mail_is_told_as_a_mail
shelf-saved-mail-as-a-file shelf::about::tests::a_saved_mail_is_told_as_a_mail
shelf-undo-out-of-sight shelf::past::tests::a_step_in_another_space_goes_there
shelf-undo-takes-all-back shelf::past::tests::a_step_back_leaves_what_came_since_from_reading_or_another_window
shelf-left-out-stays-saved shelf::two::an_opened_window_takes_left_out_names_from_the_disk_by_itself
shelf-ties-left-out-for-good shelf::two::what_belongs_to_a_folder_left_out_for_a_while_is_there_again_in_the_window_that_stayed
shelf-undo-tells-before-looking shelf::two::what_comes_back_or_in_is_not_told_while_its_folder_is_left_out
shelf-steps-old-numbers shelf::two::a_step_names_what_it_did_also_after_the_other_window
shelf-last-words-lost shelf::tests::a_changed_or_gone_file_keeps_its_last_words_and_a_left_out_one_has_none
shelf-forgotten-words-stay shelf::tests::forget_now_takes_the_last_words_of_a_gone_file_and_of_no_other
shelf-forgets-what-is-away shelf::tests::forget_now_takes_the_last_words_of_a_gone_file_and_of_no_other
shelf-gone-unseen-keeps-its-words shelf::tests::forget_now_takes_the_last_words_of_a_gone_file_and_of_no_other
shelf-forgotten-until-the-next-look shelf::tests::forget_now_takes_the_last_words_of_a_gone_file_and_of_no_other
shelf-left-out-words-kept shelf::tests::a_changed_or_gone_file_keeps_its_last_words_and_a_left_out_one_has_none
shelf-copies-left-out shelf::copy::tests::chosen_cards_are_copied_as_files_and_what_is_missing_is_said
shelf-day-said-over shelf::tests::a_kept_card_has_the_day_of_its_file_unless_one_was_said
shelf-copies-names-alone shelf::copy::tests::in_words_several_cards_come_with_their_headings_days_and_notes_and_one_alone_as_its_name
shelf-copies-groups-mixed shelf::copy::tests::in_words_several_cards_come_with_their_headings_days_and_notes_and_one_alone_as_its_name
shelf-copy-passes-over-gone shelf::copy::tests::chosen_cards_are_copied_as_files_and_what_is_missing_is_said
shelf-copy-empties-the-clipboard shelf::copy::tests::nothing_to_copy_leaves_the_clipboard_as_it_was
folder-into-an-existing-one shelf::folder::tests::a_space_goes_into_a_new_folder_with_its_groups_in_the_order_of_their_days
folder-order-as-it-lies shelf::folder::tests::a_space_goes_into_a_new_folder_with_its_groups_in_the_order_of_their_days
folder-copy-is-of-today shelf::folder::tests::a_space_goes_into_a_new_folder_with_its_groups_in_the_order_of_their_days
folder-files-of-no-day shelf::folder::names::tests::the_day_stands_once_before_the_name
folder-names-as-they-are shelf::folder::names::tests::a_name_is_safe_on_every_system_and_keeps_its_ending
folder-equal-names-meet shelf::folder::names::tests::two_of_one_name_are_told_apart_also_where_only_the_letters_size_differs
folder-months-by-the-alphabet shelf::folder::names::tests::months_stand_in_the_order_of_their_time
folder-months-as-they-lie shelf::folder::tests::months_are_read_in_the_order_of_their_time_wherever_they_lie
folder-letter-by-its-file shelf::folder::tests::a_mail_that_is_a_file_already_is_called_by_its_subject
folder-overview-unescaped shelf::folder::tests::every_link_of_the_overview_leads_to_its_file_and_nothing_in_it_is_more_than_words
folder-links-as-the-name-is shelf::folder::tests::every_link_of_the_overview_leads_to_its_file_and_nothing_in_it_is_more_than_words
folder-mail-is-its-mailbox shelf::folder::tests::a_mail_becomes_a_file_of_its_own_and_never_its_mailbox
folder-mail-by-its-old-number shelf::folder::tests::a_mail_becomes_a_file_of_its_own_and_never_its_mailbox
folder-tells-what-is-left-out shelf::folder::tests::what_can_not_come_is_named_and_what_is_left_out_is_only_counted
folder-follows-links shelf::folder::tests::what_can_not_come_is_named_and_what_is_left_out_is_only_counted
folder-takes-what-changed shelf::folder::tests::a_file_that_changes_while_it_is_copied_does_not_come
folder-keeps-half-a-file shelf::folder::tests::without_room_or_stopped_half_way_no_file_is_there_that_is_not_whole
folder-does-not-stop shelf::folder::tests::without_room_or_stopped_half_way_no_file_is_there_that_is_not_whole
desktop-folder-into-the-profile desk::tests::a_folder_is_saved_anywhere_but_among_what_justsearch_keeps_for_itself
shelf-added-unsaid shelf::two::what_an_assistant_added_comes_into_the_open_window_and_is_told_until_it_is_answered
shelf-added-is-every-card shelf::two::what_an_assistant_added_comes_into_the_open_window_and_is_told_until_it_is_answered
shelf-added-is-one-with-the-persons shelf::two::a_file_the_person_puts_in_as_well_stays_theirs_and_goes_with_nothing_an_assistant_added
shelf-step-makes-one-card shelf::two::a_file_the_person_puts_in_as_well_stays_theirs_and_goes_with_nothing_an_assistant_added
shelf-step-makes-one-card shelf::two::all_steps_back_and_forth_bring_the_card_an_assistant_put_in_and_what_was_done_with_it
shelf-step-makes-one-card shelf::two::a_step_forth_finds_the_persons_card_whatever_an_assistant_put_in_meanwhile
shelf-added-is-one-with-the-persons shelf::two::played::what_was_once_lost_in_the_space_is_there
shelf-step-makes-one-card shelf::two::played::whatever_else_is_done_in_such_a_case_nothing_the_person_made_is_lost
shelf-undo-brings-the-space shelf::two::a_step_names_what_it_did_also_after_the_other_window
shelf-reading-stops-a-step shelf::two::reading_on_does_not_stop_a_step_forward
shelf-card-says-the-first-lines shelf::about::tests::a_card_says_the_title_and_the_first_sentences_of_its_file
shelf-loss-unsaid shelf::tests::closing_takes_what_was_still_asked_for_and_says_what_it_could_not_save
desktop-folder-by-its-number-now desk::shown_tests::a_folder_is_the_one_the_page_showed_whatever_was_changed_since
desktop-opens-on-an-old-list desk::tests::opening_the_window_checks_again_unless_a_check_just_ended
desktop-rank-forgets-filter search::tests::changes_to_filters_or_current_folders_invalidate_a_prepared_ranking
desktop-lists-languages-each-time model_tools::tests::tesseract_languages_are_listed_once_per_window
desktop-chain-ignores-no-progress chain::tests::two_files_that_keep_failing_stop_the_chain_until_something_changes
desktop-chain-sums-stages chain::tests::work_moving_on_to_a_later_stage_is_progress
desktop-chain-first-index-from-zero chain::tests::a_first_index_is_progress
desktop-chain-counts-vectors-without-model chain::tests::only_work_a_run_can_do_now_counts
desktop-chain-counts-looks-without-model chain::tests::pictures_wait_only_for_a_model_that_is_there
desktop-chain-counts-photos-without-reader chain::tests::photos_wait_only_for_a_reader_that_is_there
desktop-ahead-of-the-last-run chain::tests::a_kind_can_be_done_as_soon_as_its_model_is_here
desktop-chain-counts-sounds-without-model chain::tests::recordings_wait_only_for_a_model_that_is_there
desktop-chain-ignores-pause chain::tests::the_chain_goes_on_after_a_quiet_minute_on_mains_while_work_is_on
desktop-chain-on-battery chain::tests::the_chain_goes_on_after_a_quiet_minute_on_mains_while_work_is_on
desktop-never-looks-again chain::tests::a_full_run_is_due_when_none_has_looked_for_a_day
desktop-retries-at-once chain::tests::a_full_run_is_due_when_none_has_looked_for_a_day
desktop-retries-failing-run-forever chain::tests::a_full_run_that_fails_every_time_is_tried_less_and_less_often
desktop-update-looks-old chain::tests::a_program_put_here_today_is_new_whatever_day_it_was_built
desktop-chain-without-rest chain::tests::the_chain_goes_on_after_a_quiet_minute_on_mains_while_work_is_on
desktop-chain-on-battery chain::tests::pages_to_read_again_start_no_more_runs_than_the_update_did
desktop-chain-ignores-no-progress chain::tests::pages_to_read_again_start_no_more_runs_than_the_update_did
desktop-schedule-first-told desk::closing_tests::a_check_that_ends_says_what_went_wrong_and_nothing_where_the_schedule_was_first
desktop-chain-at-full-priority desk::gentle_tests::a_chained_run_starts_at_the_lowest_priority_with_idle_disk_access
desktop-first-run-at-full-priority desk::gentle_tests::the_first_run_from_the_window_starts_at_the_lowest_priority_too
desktop-errands-side-by-side errand::a_second_errand_is_refused_while_the_first_goes_on_and_taken_once_it_has_answered
desktop-strange-words-open-a-window tests::only_a_launcher_s_words_open_a_window_and_others_are_answered_in_the_terminal
desktop-partly-names-left-out partly::tests::files_read_in_part_are_told_as_far_as_the_filters_reach_and_none_of_a_folder_left_out
desktop-unread-names-left-out unread::tests::unread_files_stand_by_reason_and_none_of_a_folder_left_out_is_named
desktop-chain-rests-after-making-room chain::tests::a_run_that_made_room_for_a_file_asked_for_stops_no_chain
desktop-chain-rests-after-forgetting chain::tests::a_run_that_gave_way_to_a_forgetting_stops_no_chain
desktop-read-next-without-end waiting::tests::a_request_begins_a_run_once_and_again_only_while_runs_end_well
desktop-download-time-at-once waiting::tests::a_download_says_its_time_once_it_ran_a_while_and_by_what_came_lately
desktop-battery-for-good waiting::tests::what_was_asked_for_on_battery_ends_with_the_mains
desktop-again-takes-the-closest waiting::tests::only_a_file_that_fits_is_found_by_an_earlier_search
desktop-stopped-download-failed model_tools::tests::a_download_somebody_stopped_is_no_failure
desktop-full-disk-unexplained support::tests::a_full_disk_says_so_in_plain_words
desktop-broken-file-unexplained support::tests::each_way_a_file_can_be_broken_is_told_as_that
desktop-restart-forgets-settings resume::tests::a_restart_knows_whether_settings_stood_open
desktop-arrived-language-still-missing desk::language_wait_tests::pages_wait_only_for_chosen_languages_that_are_not_here_yet
desktop-refusal-in-program-words desk::tests::a_change_that_met_another_one_says_what_to_do
desktop-each-minute-looks-at-kept-files desk::tests::a_window_that_only_stays_open_has_no_kept_file_looked_at_again
desktop-looks-back-too-often desk::tests::coming_back_looks_again_only_five_minutes_after_the_last_check_and_the_last_look
desktop-example-unverified examples::tests::an_example_appears_only_when_its_first_results_are_what_it_promises
desktop-search-beside-examples search::tests::a_question_tells_the_examples_of_the_start_page_to_wait_and_an_emptied_field_does_not
desktop-examples-beside-typing examples::tests::a_search_typed_meanwhile_stops_the_examples_before_their_next_search
desktop-examples-chosen-anew examples::tests::the_examples_shown_are_asked_again_first_and_alone_while_they_hold
desktop-examples-start-model examples::tests::an_example_is_searched_by_words_alone_so_no_meaning_model_starts_for_it
desktop-model-kept-forever search::tests::the_meaning_model_is_kept_between_searches_and_stops_after_its_quiet_minutes
desktop-small-picture-reads-on views::tests::a_small_picture_waits_for_no_more_of_a_word_file_than_its_first_sheet
desktop-list-waits-for-files views::tests::a_result_opened_in_the_list_has_a_helper_while_two_files_are_open
desktop-helpers-without-limit views::tests::two_files_have_a_helper_and_a_third_waits_until_one_gives_it_back
desktop-dead-drive-waited-for views::tests::a_drive_that_never_answers_is_given_up
desktop-closed-view-draws-on views::tests::a_wanted_page_waits_for_its_helper_and_a_closed_view_gives_nothing_more
desktop-picture-sent-for-each-place views::tests::a_picture_the_window_has_is_not_sent_again_unless_it_let_go_of_it
desktop-page-without-limit views::tests::a_page_is_never_drawn_wider_or_larger_than_the_limit
desktop-lost-mail-leads-on views::tests::a_mail_that_is_gone_leads_to_no_other_one
desktop-another-mail-shown views::tests::only_the_mail_that_was_asked_for_is_shown
desktop-saved-text-unchecked views::tests::a_saved_text_is_shown_only_of_the_bytes_it_was_taken_from
desktop-slide-picture-misplaced views::tests::words_in_the_picture_of_a_slide_stand_where_they_were_read
desktop-scan-line-misplaced views::tests::a_line_read_from_a_scan_stands_where_it_was_read
desktop-cut-unsaid limits::tests::a_file_says_what_of_it_is_missing_and_nothing_when_all_was_read
desktop-word-notes-lost views::tests::a_word_file_shows_what_else_the_search_knows_of_it_above_and_below
desktop-zip-as-one-text views::tests::each_file_of_an_archive_is_shown_as_its_own_kind
desktop-sound-called-damaged views::tests::a_video_with_only_sound_is_not_called_damaged
desktop-video-heavy views::tests::a_video_is_as_light_to_draw_as_a_photo
desktop-sound-asked-again preview::refused_reader_tests::a_reader_that_cannot_start_is_told_apart_from_a_page_without_preview
desktop-video-as-words views::tests::a_video_is_shown_from_its_file_and_a_recording_as_its_words
desktop-sheet-unchecked sheet_wire::tests::a_helper_can_only_say_what_a_sheet_is_made_of
desktop-cut-sheet-things-mute sheet_wire::tests::where_only_a_part_of_the_cells_came_the_things_on_them_are_still_asked
desktop-slide-words-lost slide_wire::tests::of_a_refused_slide_its_words_are_left
desktop-attached-pdf-called-as-its-mail views::tests::a_file_is_called_by_what_is_in_it
desktop-cover-beside-the-words views::tests::the_saved_cover_is_shown_of_a_letter_without_words_only
desktop-locked-file-unasked views::tests::a_name_without_words_is_asked_about
desktop-files-called-the-same views::tests::a_file_is_called_by_what_is_in_it
desktop-slide-unchecked slide_wire::tests::only_numbers_colours_and_words_of_a_slide_pass
desktop-paper-unchecked paper_wire::tests::only_what_a_sheet_is_made_of_passes
desktop-paper-notes-lost views::tests::what_no_sheet_of_a_word_file_shows_is_told_beside_it
desktop-whole-file-called-damaged views::tests::only_a_file_that_was_refused_is_called_damaged
desktop-named-file-lost-with-its-view identity::tests::a_file_found_by_its_name_is_read_in_a_newer_index_only_while_it_is_listed_as_before
desktop-named-file-unchecked identity::tests::a_file_found_by_its_name_is_read_in_a_newer_index_only_while_it_is_listed_as_before
program-files-unseen kept::tests::a_home_folder_names_what_programs_keep_and_an_ordinary_one_nothing
mail-left-out-with-the-programs kept::tests::mail_among_the_files_of_programs_is_offered_as_a_folder_of_its_own
desktop-last-change-lost desk::tests::what_was_changed_a_moment_before_the_window_closes_is_still_saved
desktop-last-stroke-lost desk::tests::what_was_done_in_a_space_just_before_closing_is_not_dropped
updates-last-answer-lost desk::tests::an_answer_about_new_versions_is_saved_when_the_window_closes_at_once
updates-compared-as-words updates::tests::a_version_is_newer_by_its_numbers_and_a_trial_build_has_none
updates-unstarted-unsaid updates::tests::an_update_that_could_not_begin_is_said_by_the_next_window
updates-unstarted-stays-closed updates::tests::after_restart_the_window_comes_back_also_where_nothing_could_begin
updates-copy-stays-in-the-way updates::tests::an_update_that_could_not_begin_is_said_by_the_next_window
updates-weekly-failure-told updates::tests::a_weekly_look_fails_without_a_word_and_a_pressed_one_says_so
desktop-folder-name-means-files leave_out::tests::a_name_is_saved_as_what_here_has_it
feedback-draft-outlives-send feedback::tests::what_was_sent_is_no_draft_any_more_and_what_was_written_since_is_one
desktop-given-up-still-waits original::tests::a_file_whose_reading_was_given_up_is_not_called_unread
desktop-refusal-without-reason views::tests::a_file_that_cannot_be_shown_says_why
desktop-scan-words-twice views::tests::what_a_scan_says_itself_is_not_counted_again
desktop-log-as-code views::tests::a_note_a_log_and_code_are_told_apart_by_their_names
desktop-model-outlives-removal search::tests::a_removed_meaning_model_stops_at_once
desktop-search-holds-the-index search::tests::what_a_search_holds_is_let_go_and_no_question_is_lost_by_it
desktop-typing-waits-for-meaning search::tests::a_keystroke_is_asked_by_words_and_the_window_asks_meaning_itself
desktop-heavy-file-forgotten heavy::tests::the_file_that_was_being_drawn_is_shown_as_words_and_then_not_at_all
desktop-heavy-file-gone-when-closed heavy::tests::the_file_that_was_being_drawn_is_shown_as_words_and_then_not_at_all
desktop-neighbour-blamed heavy::tests::when_nothing_is_drawn_the_one_used_last_is_meant
desktop-costly-neighbour-spared heavy::tests::an_ordinary_file_is_not_blamed_for_a_costly_one_beside_it
desktop-neighbour-counted heavy::tests::of_two_costly_ones_the_costlier_is_named_and_both_stay_words_unless_opened
desktop-open-file-stays-closed resume::tests::the_open_file_comes_back_once_and_the_heavy_one_is_named
desktop-small-pictures-come-back resume::tests::small_pictures_stay_away_when_nobody_knows_what_stopped_the_window
CASES
 # The net under the page.
 python3 -I -B tools/checks.py built jsr-sys --features letter,planted --lib <<'CASES' || exit 1
net-lets-it-hang window::net::tests::a_page_that_works_on_without_an_answer_is_ended
net-ends-a-starved-page window::net::tests::a_busy_computer_gives_the_page_more_time
net-ignores-memory window::net::tests::a_page_that_takes_too_much_memory_is_ended_even_if_it_answers
net-never-rests window::net::tests::nobody_looks_while_nothing_is_drawn
net-forgets-the-program window::net::tests::what_the_program_itself_takes_on_for_the_page_counts_too
net-rests-too-early window::net::tests::while_the_memory_still_grows_nobody_rests_and_no_drawing_starts_the_count_anew
net-waits-for-the-limit window::net::tests::a_silent_page_that_soon_takes_too_much_is_ended_before_it_does
net-counts-sleep window::net::tests::after_the_computer_slept_the_page_gets_its_whole_time
window-outlives-closing window::leaving::tests::a_closed_window_ends_its_program_though_its_thread_hangs
last-message-cut-off window::leaving::tests::the_last_message_stays_until_it_is_read
CASES
 # One window for one profile.
 python3 -I -B tools/checks.py built jsr-api --features planted --lib <<'CASES' || exit 1
second-start-opens-a-window personal::one_window::tests::a_second_start_calls_the_window_and_ends_and_other_profiles_stay_apart
silent-window-locks-out personal::one_window::tests::a_window_that_ended_or_never_answers_locks_nobody_out
closed-window-swallows-a-start personal::one_window::tests::a_window_that_answers_and_is_closed_at_once_swallows_no_start
CASES
 # How the page is painted.
 python3 -I -B tools/checks.py built jsr-sys --features letter,planted --lib <<'CASES' || exit 1
painting-trusts-the-name window::painting::tests::a_card_counts_only_if_it_opens
painting-by-a-stand-in window::painting::tests::only_without_a_card_the_processor_paints
painting-slow-beside-a-card window::painting::tests::only_without_a_card_the_processor_paints
painting-own-value-lost window::painting::tests::a_value_that_is_set_stays_and_the_window_starts_anew_only_once
CASES
fi

# A sound replacement must really become the live index, not merely finish reading.
python3 -I -B tools/checks.py built jsr --features planted --test rebuild <<'CASES' || exit 1
desktop-rebuild-never-releases-ready-copy keep_serving::requested_rebuild_publishes_a_different_complete_index_and_keeps_originals_and_unknown_settings
CASES
