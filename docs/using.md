# Using JustSearch

## The window

- **First start.** Choose your home folder or another folder, then **Start searching**. You
  can search while JustSearch is still reading.
- **One window.** Starting JustSearch again brings the open window to the front.
- **Search.** Type a name or some words you remember. The best answer comes first. When several
  pictures match, they stand in one line on top. The funnel in the search bar narrows a search to a
  kind of file, a folder or the time a file was last changed. While you work in the window, new
  files are noticed within about five minutes, later during a long reading. A ring in the bar appears while JustSearch is reading
  or needs something. Press it to see how far the reading is.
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
| Words said in a recording (554 MB) | WAV files | yes |
| iPhone photos (HEIC), what a video shows | name and date | yes |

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
  Of a video four still frames are looked at, with `ffmpeg` and `bubblewrap` on Linux.
  What is said in a video is not searched. “Photo …” brings no videos
  and “Video …” no photos.
- On Linux an opened video or recording plays in the window, with the same two programs and just as
  shut in: **Space** plays and pauses, the arrow keys go five seconds. It starts at the place that
  was found; in a recording with its words a click on a sentence plays it from there. Opened again while the
  window stays open, it goes on where you left it. Nothing plays
  by itself, one thing plays at a time, and the file is only read. Where a file can't be played here
  the window says so, and **Open original** plays it in your own program, as on Windows for now.
- With **Speech in recordings** (settings, a download of 554 MB), talks, voice notes and meetings are found
  by words said in them. A recording of up to five minutes is heard whole; of a longer one the
  first minute and then one in five, at most 24, each with its time above its words. An hour-long
  talk takes about two minutes, once, and up to 1.9 GB of memory meanwhile. WAV files work
  everywhere; MP3, M4A, Ogg and others with `ffmpeg` and `bubblewrap` on Linux.
- JustSearch brings no decoder of its own and fetches none. Without these programs, and on Windows
  for now, such files are found by name and date.
- The Ubuntu package asks `apt` for all of these programs. **Ubuntu 24.04 lets `bubblewrap` work only
  where it is allowed;** the package brings that permission for JustSearch's own programs and what
  they start, and takes it away again. In a build of your own such files are found by name there.

## What is left out

Password stores, key files, the data of common browsers and the sign-ins of some command line programs
are left out from the start. The settings show the names, and you can add to them. Some folders
and sign-in files of other programs are left out too, though the settings do not list them.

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

A folder or name you leave out is no longer searched. What was read from it before stays on
your computer until **Delete all JustSearch data**, at the end of the settings.

## Update and remove

- **Update:** close the window, then install the newer file over the old one. Your choices, Spaces
  and index stay. When an update changes the form of the index, your files are read again.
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
  installed, Tesseract reads them instead, in the scan languages you choose. On Windows, scans in Greek,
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
