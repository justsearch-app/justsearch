# JustSearch

Find the file you remember, even when you have forgotten its name or where you saved it.
You might remember what you bought, a sentence in an attachment or the subject of a scan.
JustSearch gets you back to the right original.

It is for anyone with years of documents, scans, photos and mail on their own computer:
letters and bills, contracts, spreadsheets, a Thunderbird mailbox. It runs on Windows 11 and
Ubuntu, and everything it reads stays there.

![A search for "delivery note lumen". Photographed delivery notes stand in one line on top, below them a mail and scanned PDFs, with the words marked.](docs/pictures/search.png)

## What it does

- **Search by words** from inside your files, by their names, or both. You can search while it
  is still reading.
- **Look without leaving.** Enter unfolds a result where your words stand, Enter again opens the
  file large. The original and its folder are one key away.
- **Keep what belongs together** as cards in a Space: your own files, where you want them.
- **Text in scans, search by meaning, what pictures show, speech in recordings.** Four downloads,
  only if you want them.
- **Works with assistants.** Claude Code, Codex, GitHub Copilot and, on Linux, Claude Desktop
  can search your files, if you connect them.

![A Space named Harbour Clinic: a photographed delivery note, a mail, a schedule and an invoice as cards, some of them in groups.](docs/pictures/space.png)

| Found by | Windows 11 | Ubuntu |
|---|---|---|
| Words in documents, spreadsheets, mail | yes | yes |
| Words in scans and photos (68 MB) | yes | yes |
| The same said in other words (164 MB) | yes | yes |
| What a photo shows (316 MB) | yes | yes |
| Words said in a recording (554 MB) | WAV files | yes |
| iPhone photos (HEIC), what a video shows | name and date | yes |

On Ubuntu, `apt` brings a few more programs for the last two:
[which ones, and why](docs/using.md#photos-videos-and-recordings).

## What stays on your computer

- Your files, what JustSearch reads from them and your searches. It reads only the folders you
  choose and never moves or changes anything in them.
- Password stores, key files, the data of common browsers and the sign-ins of some command line programs
  are left out from the start. The settings show the names, and you can add to them. The places of a few
  programs are left out without standing there.
- The index is a copy of the words in your files. Only your account may read it, but it is
  **not encrypted**: whoever can read your disk can read it too.
- JustSearch goes online for two things, each when you press the button for it: a download
  (from Hugging Face or GitHub), and **Send** in a feedback note. It does not look for updates.
- If you connect an [assistant](docs/using.md#ai-assistants), the passages and file paths it asks
  for can reach that assistant's provider.

## Install

Both files and their fingerprints are on the [download page](https://github.com/justsearch-app/justsearch/releases).

- **Windows 11, 64-bit:** open the setup file (about 50 MB). You need no administrator password.
  Windows may still warn while the program is new: choose **More info**, then **Run anyway**.
  Afterwards **JustSearch Desktop** is in the Start menu.
- **Ubuntu 24.04 or newer, 64-bit (amd64):** in the folder with the package (about 40 MB), run
  `sudo apt install ./justsearch-desktop_*.deb`. It also fetches the system parts JustSearch needs, up
  to about 60 MB. Afterwards **JustSearch Desktop** is in the menu.

Choose a folder, press **Start searching** and type a few words. The window is in English or German,
as your computer is; you can choose in its settings. Your files can be in other languages. The index takes
about half the size of your documents. The former JustSearch was another program and is left alone;
its index and settings are not taken over.

**To update,** close the window and install the newer file over the old one. **To remove it,** see
[Update and remove](docs/using.md#update-and-remove): on Ubuntu there is a step before `apt remove`.

**If the window does not open** or something else goes wrong, write it on the
[issue page](https://github.com/justsearch-app/justsearch/issues). Everybody can read what stands
there, so leave out private things. In the window, **Feedback** reaches us directly.
A security weakness is better [reported privately](SECURITY.md).

## More

- [Using JustSearch](docs/using.md): the window, kinds of files, the terminal, assistants, where
  things are, limits
- From the source: `cargo test --offline --locked` runs the tests. All libraries lie in `vendor/`, so
  neither building nor testing needs the network. The tests need
  Python 3 and, for six of them, `bubblewrap`; more in
  [building and checks](docs/building-and-checks.md).
- For developers: [how it works](docs/how-it-works.md), [code rules](docs/code-rules.md), [dependencies](docs/dependencies.md), [data for the
  checks](docs/data.md), [packaging](packaging/README.md)

## Licence

JustSearch's own code is under the [Apache License 2.0](LICENSE).

JustSearch is made with the work of others. Their names, licences and notices come with the
installed program: `LICENCES.txt` in its folder on Windows,
`/usr/share/doc/justsearch-desktop/copyright` on Ubuntu.

Maintained by [Elias Justus](https://github.com/eliasjustus).
