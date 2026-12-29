<p align="center"><img src="docs/pictures/icon.png" width="96" alt=""></p>

<h1 align="center">JustSearch</h1>

<p align="center"><b>Find the file you remember, even when you have forgotten its name or where you saved it.</b></p>

<p align="center">Find out which of your files contains the words you remember, without opening them one by one.
With a small download, scanned PDFs too. If you only remember what it was about, another download searches by meaning.
All on your own computer.</p>

<p align="center">Free and open source, for Windows 11 and Ubuntu.</p>

<p align="center">
  <a href="https://github.com/justsearch-app/justsearch/releases/download/v0.10.0/JustSearch-0.10.0-x64-setup.exe"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/windows-dark.png"><img src="docs/pictures/windows-light.png" width="246" alt="Download for Windows 11, 55 MB"></picture></a>
  <a href="https://github.com/justsearch-app/justsearch/releases/download/v0.10.0/justsearch-desktop_0.10.0_amd64.deb"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/ubuntu-dark.png"><img src="docs/pictures/ubuntu-light.png" width="246" alt="Download for Ubuntu 24.04 or newer, 44 MB"></picture></a>
</p>

<p align="center"><a href="#install">How to install</a></p>

https://github.com/user-attachments/assets/704a54f5-4d9b-4935-ba02-eba67d9cd381

<p align="center"><i>The first start, in about a minute. No sound. The program is real, the files are invented. Finding words in photos takes an extra download (68 MB) that you don't see here.</i></p>

## Why I built it

I can find almost anything on the internet with Google. Why isn't it just as easy to find something on
my own computer? That question is how JustSearch started.

Search was the first part. Now I'm working on the next one: how to better organize what you find.

## Find it

Type what you remember. JustSearch looks inside your PDFs, Word and Excel files, mail, scans and photos,
not only at their names, and shows you the place it found.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/find-dark.png"><img src="docs/pictures/find-light.png" alt="A search for lighthouse. It finds a photo of a lighthouse and a file called letter 3b.pdf, unfolded where it says: School trip to the lighthouse."></picture>

Five searches in invented files:

| You type | It finds | Extra download |
|---|---|---|
| cat | the landlord's letter that allows one, `document(5).pdf` | none |
| guarantee | a photographed receipt, as in the film | 68 MB |
| stolen bike | the insurance policy, which only says "Theft, also of bicycles" | 164 MB |
| lighthouse | a photo of one, as in the picture above | 316 MB |
| forty centimetres | the voice note in which somebody says it | 554 MB |

You choose which of these downloads you want. What works on Windows and what on Ubuntu stands in
[the guide](docs/using.md#what-can-be-found).

## Organize it

Keep what you found as cards in a Space: files, photos or just one sentence. Group them, draw
on a PDF or a photo, and come back to them later. Your files stay where they are, unchanged.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/space-dark.png"><img src="docs/pictures/space-light.png" alt="A Space named The flat with three groups. The cat: one sentence from the landlord's letter and a photo of the cat. The rent: a letter about the new rent. The washing machine: a photographed receipt, the end of its guarantee circled in red."></picture>

Two versions of the same letter? See them side by side, with the words that differ marked.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/compare-dark.png"><img src="docs/pictures/compare-light.png" alt="Two letters about the rent side by side. The years and amounts that differ are marked."></picture>

Claude Code, Codex, GitHub Copilot and, on Linux, Claude Desktop can search your files and put what
they find into a Space, if you [connect them](docs/using.md#ai-assistants). So far this
has been tried on Linux only.

## Not for you if

- you use a Mac. There is no version for it.
- your mail is only online or only in Outlook. JustSearch reads Thunderbird's mail, saved mails and Outlook
  data files (`.pst`).
- everything it keeps must be encrypted. The next part says what it keeps.

## What stays on your computer

- **Your files, what is read from them and your searches.** JustSearch reads only the folders you
  choose and never moves or changes your documents, photos or mail. Password stores, key files and the data of common
  browsers are [left out from the start](docs/using.md#what-is-left-out).
- **The index is not encrypted.** It is a copy of the words in your files, about half their size. Other
  ordinary accounts on the computer can't read it, but whoever can read your disk can.
- **It goes online only when you ask it to:** for a download, to
  [send feedback](docs/using.md#the-window), or to look for a new version. If you say yes to keeping it up to
  date, it asks GitHub once a week while its window is open and once more before it installs, and downloads and
  installs what is newer. Nothing about you or your files is sent; GitHub sees your internet address, as with any download.
- **An assistant you connect can pass things on:** the passages, file paths and contents of a
  Space it asks for can reach its provider.

## Install

- **Windows 11, 64-bit:** open the downloaded setup. You need no administrator password. Windows may
  warn while the program is new: choose **More info**, then **Run anyway**.
- **Ubuntu 24.04 or newer, 64-bit (amd64):** in the folder with the download, run
  `sudo apt install ./justsearch-desktop_*.deb`. It also fetches up to about 60 MB of system parts.

Open **JustSearch Desktop** from the menu, press **Choose your folders**, pick one, then **Start searching**
and type a few words. You can search while it still reads; scans take a few seconds a page. The window is
in English or German; your files can be in other languages.

The [download page](https://github.com/justsearch-app/justsearch/releases) has the fingerprints of both
files. [How to update or remove it](docs/using.md#update-and-remove): read this before `apt remove` on
Ubuntu, or your settings and index stay behind.

## Help and more

- Something goes wrong? Press **Feedback** in the window, which reaches us directly, or write on the
  [issue page](https://github.com/justsearch-app/justsearch/issues). Everybody can read that page, so
  leave out private things. Please [report a security weakness privately](SECURITY.md).
- [Using JustSearch](docs/using.md): the window, the terminal, assistants, where things are, limits
- [Helping with JustSearch](CONTRIBUTING.md): what helps, and how changes to the code get in
- For developers: [how it works](docs/how-it-works.md), [building and checks](docs/building-and-checks.md),
  [code rules](docs/code-rules.md), [dependencies](docs/dependencies.md), [data for the checks](docs/data.md),
  [packaging](packaging/README.md)

JustSearch's own code is under the [Apache License 2.0](LICENSE). It is made with the work of others:
their names, licences and notices come with the installed program, in `LICENCES.txt` in its folder on
Windows and in `/usr/share/doc/justsearch-desktop/copyright` on Ubuntu.

Maintained by [Elias Justus](https://github.com/eliasjustus).
