# Using JustSearch

## The window

- **First start.** Choose your home folder or another folder, then **Start searching**. You
  can search while JustSearch is still reading.
- **One window.** Starting JustSearch again brings the open window to the front.
- **Search.** Type a name or some words you remember. The best answer comes first. When several
  pictures match, they stand in one line on top. The funnel in the search bar narrows a search to a
  kind of file, a folder or a time, and can put the newest first. Both go by the day a letter, a
  mail or a photo is from; a file without such a day goes by the day it was last changed. A time
  also finds what you changed in it, however old the letter is. A mail counts only by the day
  it was sent. While you work in the window, new
  files are noticed within about five minutes, later during a long reading. A ring in the bar appears while JustSearch is reading
  or needs something. Press it to see what can be found already and about when the rest is ready.
  Where something isn't read yet, pressing those words offers to read that file next, or to ask the
  same search again once everything is read.
- **Look.** Enter unfolds a result at the part that was found. Enter again opens the file large,
  with your words marked. The button with the arrow (Ctrl+Enter) opens it in its own program; the
  menu beside it has the rest, such as **Show folder**. Ctrl+F finds a word inside an open file.
  When the text cannot be fully trusted (only part read, read from a scan, hidden table cells), a
  few words say so.
- **The Space** fills the window behind the search. **Keep**, or the pin on a result, lays a file
  there as a card; you can also drag it out of the results. A card shows the file as it looks, and
  after a search the place that was found. Pull its edges to see more. Words selected in an open
  file can be kept as a card of their own. Move cards, group them, link them, or let **Arrange**
  do it; every step can be undone. You can have several Spaces with names, and they are still
  there after closing. A card is not a copy: your files stay where they are.
  Where the groups are months, a file you keep goes under its own month; what lies there makes room.
- **To search only in a Space,** press the filters beside the search, then **Search in**, **This Space**. It
  searches the files that lie in the Space in front of you, of a mailbox only the mails you
  kept. Go to another Space and that one is searched.
- **Copy cards** (Ctrl+C) and paste them into a folder as files, or into a text as a list: the names
  under the headings of their groups, with the day and your notes.
- **To put a whole matter together,** search for a name and press **Collect 7 files**. You can add other
  names with Enter. Press **Make Space** to keep the matching files together, sorted by month.
- **Files you moved or renamed** are found again after the next check. One line offers them; press
  **Use them there** and their cards go on at the new place. Nothing changes before you press.
- **To give a Space to somebody,** choose **Save as folder…** in its menu. A new folder gets a copy
  of each file, sorted by groups and days, a mail of a mailbox as a file of its own, and
  `Overview.html`, which shows the Space for reading and printing. It has the notes you typed, not
  what you drew. Files left out of Search do not come along.
- **Draw** (Ctrl+D) on the pages of PDFs, pictures and slides and on the ground of the Space: pen,
  highlighter, typed words, eraser, and a hand to move what is drawn. Keep the button down at the end
  of a stroke and it becomes a clean line, arrow, circle, box, triangle or curve. Turning the wheel meanwhile makes it thicker or
  thinner. Drawings belong to the card, never to your file: they go when you take the card out, and come
  back with Undo. If you leave a file or its folder out of Search, its drawings are gone once JustSearch closes.
- **Compare.** Choose **Compare with another file** in the menu of a result (Ctrl+H), then the
  other file. Both stand side by side with their differences marked; Alt+Down and Alt+Up go
  through them. In a narrow window one is seen at a time.
- **Language.** English or German, as your computer is. Settings, **Look** changes it at once. The command line and what
  assistants read stay English.
- **Settings** (Ctrl+,) lie in the window as cards: your files and how they are read, what a search
  can find, the look, assistants, and keys and help. Escape, the × or a press beside the cards leads
  back. Choices act at once, also a name you leave out. Removing a folder, reading again what
  you left out, a folder's new place and scan languages are taken when you close the settings; until
  then you can take them back there. **Files** shows how much has been read, and names the files
  that could not be read, and why.
- **Reading while the window is closed** happens only with **Also when JustSearch is closed**
  (settings, **Files**). Otherwise it ends within 15 minutes after you close the window, and opening
  the window looks once for files added, changed or moved meanwhile. For a file that came since,
  **Check for new files** stands where nothing was found, and **Check now** in the settings.
- **To pause,** turn off **Read new files** (settings, **Files**). Searching still works.
- **Help** (F1) lists what you can type and all keys.
- **Feedback:** the button in the lower left corner, or **Send feedback** in the settings. Sent are your text, your email address if you
  give one, the version of JustSearch, and Windows or Linux. When you write about a search, its
  words stand in the text, where you can change or remove them. What you wrote but did not send
  waits on your computer, with your address, until you send or erase it. Of what you sent, JustSearch keeps the start there, so that a later
  version can tell you that it is done.

## What can be found

| Found by | Windows 11 | Ubuntu |
|---|---|---|
| Words in documents, spreadsheets, mail | yes | yes |
| Words in scans and photos (68 MB) | yes | yes |
| Passages that say the same in other words (164 MB) | yes | yes |
| What a photo shows (316 MB) | yes | yes |
| Words said in a recording (554 MB) | yes | yes |
| What a video shows (with the photos) | yes | yes |
| iPhone photos (HEIC) | name and date | yes |

Entries with a size need a download, from Hugging Face or GitHub. It comes only when you ask for it. On Ubuntu, `apt` brings a few more programs for the last two; the next part says which, and why.

## Photos, videos and recordings

- From a photo JustSearch keeps the day and the nearest town, never the exact position, and looks
  the town up on your computer.
- **iPhone photos** (`.heic`, `.heif`) are shown and read with a picture program of your Linux
  system: ImageMagick 7, or `heif-thumbnailer` as on an ordinary Ubuntu desktop, each with its
  HEVC decoder (on Ubuntu the package `libheif-plugin-libde265`), and `bubblewrap`, which shuts
  that program in. Once they are there, a later run reads the photos.
- With **What pictures show** (settings, a download of 316 MB), photos that look like what you typed follow
  those found by name, place and words: “dog in the snow”. They are suggestions and marked “Looks
  like it”. Each picture is looked at once, for about 3 seconds, after everything else is read.
  Of a video four still frames are looked at, with `ffmpeg` and `bubblewrap` on Linux, on Windows
  with what Windows itself can play. When all else is done, longer ones are looked at in more places: 12 from
  2½ minutes on, 36 from 5 and 108 from 20. The video opens at the place that looks most like what you typed.
  What is said in a video is not searched. “Photo …” brings no videos
  and “Video …” no photos.
- A video or recording plays in the window: right on its card in the Space, with **Play** on the card, or larger once it is opened. Then
  **Space** plays and pauses, the arrow keys go five seconds. It starts at the place that was found,
  a recording with the sentence your word is in; opened, a click on a sentence plays it from there.
  A card goes on where you left it, also after a restart. Opening a card that plays goes on in the
  large view. Nothing plays by itself, one thing plays at a time, and the file is only read. Where
  a file can't be played here the window says so, and **Open original** plays it in your own
  program. On Linux this takes the same two programs, on Windows what Windows itself can play. The
  part that reads the file is shut in: it reaches no other file and no network.
- With **Speech in recordings** (settings, a download of 554 MB), talks, voice notes and meetings are found
  by words said in them. A recording of up to five minutes is heard whole; of a longer one the
  first minute and then one in five, at most 24, each with its time above its words. An hour-long
  talk takes about two minutes, once, and up to 1.9 GB of memory meanwhile. MP3, M4A, AAC,
  Ogg, Opus, FLAC, AIFF and WAV files need nothing else. WMA, AMR and Speex files, telephone recordings in GSM and a few rare kinds of AAC are heard on
  Linux with `ffmpeg` and `bubblewrap`; elsewhere they are found by name and date.
- For iPhone photos and videos JustSearch brings no decoder of its own and fetches none. Without these programs such files
  are found by name and date, and on Windows for now iPhone photos too.
- The Ubuntu package asks `apt` for all of these programs. **Ubuntu 24.04 lets `bubblewrap` work only
  where it is allowed;** the package brings that permission for JustSearch's own programs and what
  they start, and takes it away again. In a build of your own such files are found by name there.

## What is left out

Password stores, key files, the data of common browsers and the sign-ins of some command line programs
are left out from the start. The settings show the names, and you can add to them. Some folders
and sign-in files of other programs are left out too, though the settings do not list them.

A home folder also holds what programs store for themselves: `AppData` on Windows, and folders whose
name begins with a dot. When you choose your home folder, these stay out unless you turn on **Also
search what programs store**. Mail that is found among them is offered as a folder of its own. In the
settings they stand among the names left out in that folder, and a press takes them in. On the command
line it is `jsr folders with-programs <folder>`. A home folder chosen in version 0.9.0 is still read with
all of this, until you remove it in the settings and choose it again, or call `jsr folders without-programs <folder>`.

## The terminal

The installed command `jsr` uses the same index as the window. On Windows, open the terminal in
`%LOCALAPPDATA%\Programs\JustSearch Desktop` and type `.\jsr` instead.

```sh
jsr folders add ~/Documents      # choose a folder
jsr run                          # read what is new, for up to 15 minutes
jsr search mine 'renewal 8742'   # search names and text
jsr state                        # what has been read and what is waiting
```

Folders chosen in the window need no `jsr folders add`. While the window reads, `jsr run` leaves the
work to it.

Run `jsr run` again to go on where it stopped. You can also keep a separate index of some
folders, for example for a script or an assistant:

```sh
mkdir -p ~/indexes
jsr index ~/Documents ~/indexes/documents
jsr search ~/indexes/documents 'annual report' --json
jsr update ~/indexes/documents   # after files have changed
```

**A separate index leaves nothing out by itself,** not even key files or password stores: choose its folders
with that in mind, above all for an assistant.

Reports of a run and the last line of a search are JSON, made for scripts. `jsr help` lists all
commands. The [command reference](../crates/jsr/README.md) explains them.

## AI assistants

Claude Code, Codex, GitHub Copilot and, on Linux, Claude Desktop can search your index. In the window, open the
settings and look for **AI assistants**. Or in a terminal:

```sh
jsr assistants connect claude --share-paths-and-passages
jsr assistants disconnect claude
```

Use `codex`, `copilot` or `claude-desktop` for the others. Then open a new session of the assistant. Quit
Claude Desktop and open it again: it reads its settings only when it starts. Claude on the web or on a phone
does not reach JustSearch. For Copilot one connection serves its CLI and GitHub's desktop app, in sessions
on this computer. If you only have the app, start it once before you connect. Copilot in an editor or on
github.com has settings of its own.

- Connecting sends nothing by itself. When the assistant searches or reads, the passages, file
  paths and contents of a Space it receives can reach its provider. What was shared cannot be taken back.
- The assistant can search, read the text JustSearch has read, gather everything that names a client,
  person or project, and show it to you as a Space. It gets no permission to change files, the index
  or your settings. To a Space you made or changed it can only add files.
- Ask in your own words, such as "Put together everything about Harbour Clinic, sorted by the dates
  we dealt with them, and show it to me in JustSearch". Later you can have files added to that Space
  or taken out. Files stay where they are.
- It also works while the window is closed.
- Disconnecting stops the next request, even from a session that is already open.
- The settings show when an assistant last used JustSearch. Only that time is kept, on this computer, and it goes
  with the connection.

[More on what is written where, and what has been tested](how-it-works.md#search-from-an-assistant).

## Where things are

| | Windows | Ubuntu |
|---|---|---|
| Programs | `%LOCALAPPDATA%\Programs\JustSearch Desktop` | `/usr/lib/justsearch-desktop` |
| Your choices | `%APPDATA%\JustSearch Desktop` | `~/.config/justsearch-desktop` |
| Index, Spaces, downloads | `%LOCALAPPDATA%\JustSearch Desktop` | `~/.local/share/justsearch-desktop`, `~/.local/state/justsearch-desktop` |

`jsr data` shows what is kept, where, and how much. The index is not encrypted.

**What JustSearch forgets.** It keeps the text it read from your files. When a file is deleted, its
text goes too, one to two weeks later. Now and then it takes a week more, while a file that cannot
be read just now may be the same one under another name. The same goes for earlier versions of a
file you changed. If a hundred or more files disappear within a week, their text stays a month or a
little longer, because reading that many again can take days. A folder you remove or a name you
leave out is no longer searched, and what was read from it goes in one of the next checks. After
reading everything again, what was read before goes once the new reading is a week old and has
everything.

- **Forget deleted files…** in the settings, under **Files**, does it at once, also while reading is
  paused. In the terminal it is `jsr forget mine`. If you changed a file and JustSearch has not read
  it again yet, its earlier text goes in one of the checks after that. It says when something is left.
- **What stays:** files on a drive that is not connected or whose folder cannot be reached, files
  that are only online now, text that another copy still has (one in the trash of a chosen folder
  counts), and what you put into a Space: passages, notes, drawings. A card of a whole file keeps
  its name.
- **What it cannot do:** it does not wipe the disk's free space, change your backups or take back
  what an assistant received. JustSearch has to run: while reading is paused, only the button works.

## Update and remove

- **Keep it up to date:** JustSearch asks once whether to do that by itself. If you say yes, it asks GitHub
  once a week while its window is open, downloads a newer version and installs it when you close the window,
  or at once with **Restart to update**. Right before installing it asks once more whether that version is
  still the newest. Your choices, Spaces and index stay. You can change your
  answer in the settings, where **Look for a new version** also looks at once, whatever you answered.
  - Some updates read your files again. Such a one waits until you press **Update**.
  - On Ubuntu an update needs your password. If you close the question, the version you have stays, and only
    **Restart to update** asks again for that version.
  - On Windows an update waits while an assistant or a terminal is using JustSearch.
  - Without enough free space on the disk an update waits, and **Restart to update** says so.
  - Shutting the computer down installs nothing. If an update is cut short, JustSearch puts itself in order: on
    Windows at once or when you sign in again, on Ubuntu with the button **Finish**.
- **Update by hand:** close the window, then install the newer file over the old one. Nothing is lost.
- **Remove on Windows:** Windows Settings, Apps, Installed apps, JustSearch Desktop, Uninstall. It
  asks whether your settings, Spaces, index and downloads go too.
- **Remove on Ubuntu:** close the window, then run `jsr data delete`. **It deletes your settings,
  index, Spaces and downloads at once, without asking.** When it says “Deleted”, run `sudo apt
  remove justsearch-desktop`; `sudo apt autoremove` then takes away the system parts nothing else
  needs. If JustSearch is already removed, install it once more for this. To keep your data, run
  instead `jsr schedule off`, `jsr shortcut disable` and `jsr assistants disconnect claude` (or
  `claude-desktop`, `codex`, `copilot`) for what you had turned on. Your own files are never touched. Delete an index
  of your own making, such as `~/indexes`, yourself.
- **The former JustSearch** (0.3.6 and older) was another program. It is left alone; its index and
  settings are not taken over.

## Limits

- There is no version for macOS.
- Databases are found by name only. The [extract reference](../crates/extract/README.md) lists
  every kind of file that is read.
- Reading takes time, scans and searching by meaning most of all: a scanned page a few seconds, so
  250 pages about 25 minutes. What has been read can be
  searched meanwhile.
- Scans are read in languages of Latin and Cyrillic script, Chinese, Japanese and Korean. On Linux with Tesseract
  installed, Tesseract reads them instead, in the scan languages you choose. If the download
  **Text in scans** is there too, photographed pages are read once more with it, after everything else. On Windows, scans in Greek,
  Arabic or Hebrew are not read yet.
- The index takes about half the size of your documents: in our tests 40 % for 2,001 mixed files
  and 63 % for 200 small ones.
- What was read stays searchable while an original is offline; its pages and the original need the
  file itself.
- Some files, such as calendars, saved web pages and old `.doc` files, can be read in the window but
  are not opened in another program. JustSearch shows them in your file manager instead.
- On Linux, a file whose name another program cannot represent exactly can be searched and read
  here, but is not handed to that program: it might open another file with a similar name.
- JustSearch can set up the [keyboard shortcut](how-it-works.md#open-the-window-with-the-keyboard)
  that opens the window on KDE Plasma and Windows only. Elsewhere, set it in the desktop's own settings.
