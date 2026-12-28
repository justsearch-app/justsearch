# packaging

Builds what a person installs. The programs do the delicate part themselves
(`jsr programs`, [crates/jsr/README.md](../crates/jsr/README.md#installed-programs)); this folder only wraps them.

Both `build.py` take the version from Git and refuse uncommitted files. From an unpacked source archive, first run
`git init && git add -Af && git commit -m start`.

## Windows 11 x64

```sh
packaging/windows/build.py <out folder>          # from a committed checkout
packaging/windows/trial.py models <setup.exe> <out> --docs <folder> --models <folder>
packaging/windows/trial.py window <setup.exe> <out>
packaging/windows/trial.py life <setup.exe> <out> --older <an earlier setup.exe>
packaging/windows/trial.py leave <setup.exe> <out>
```

`build.py` builds the five programs, adds the model runtime, four Visual C++ files, the WebView2 loader, the
licences and the tester's page, and prints the SHA-256 of every file inside and of the setup. It refuses
uncommitted files, a program that needs a file nobody ships, and a program that holds a path of the building
computer. What comes from outside stands with its address and hash in `windows/inputs.json`.

`trial.py` installs the setup on a fresh copy of the clean Windows machine (`tools/windows.py`) without network,
as an ordinary user, and checks each promise. A real model download is therefore not covered.

- **Place.** `%LOCALAPPDATA%\Programs\JustSearch Desktop`, for one user, without administrator rights. The folder
  cannot be chosen, so that only a folder of ours is ever replaced. Names and uninstall entry differ from the older
  JustSearch, which is neither read nor touched.
- **Signing.** `--sign <command>` is the one place. Our five programs, setup and uninstaller are signed through it,
  in place; without it all are unsigned and Windows warns.
- **The Visual C++ files** may be passed on only by somebody with a Visual Studio licence (the free Community
  edition has the same "Distributable Code" section). `licences/visual-cpp.txt` carries the terms for users.
  Windows does not update these copies; a new build must.
- **Version.** Test builds carry date and commit. `--release 1.0.0`, on Windows and Ubuntu alike, names a version for
  everybody instead; a feedback note then says both number and commit. apt takes any release for newer than any test build.
- **News.** `news.json` says which version this is, in a few words what changed, in English and German, and in
  `again_before` the first version whose index needs no reading anew, or `null`. A release is not built while it names
  another version. `again.py` finds out from both packages whether `again_before` is true.
- **The signed list.** `list.py` adds name, size and SHA-256 of both packages to the news and signs that as
  `version.json` and `version.json.sig` ([crates/update](../crates/update/README.md)). An installed JustSearch asks
  the latest release for them and installs only what they name. A release whose list isn't uploaded, or not signed
  with the key in `crates/update/release-key.txt`, is installed by nobody's JustSearch. `build.py --release` stops
  while that key is missing.
  Never give a version number out twice: a computer that already fetched the first package under it installs that one.
  A release that has to be taken back is followed by a higher number. `again_before` is `null` or a whole number such
  as `0.10.0`; with anything else in it nobody's JustSearch believes the list.
- **Trying an update.** `build.py --release 0.9.8 --trial-key <public key>` makes a package that believes that key
  instead and can be sent to a server on the same computer. Never give one out. With two of them and a list signed
  by `list.py`, `linux/trial.py --renew` and `windows/trial.py update` run the real update: through the window, with
  refused passwords, open assistants, killed installations and Windows restarted in the middle.
- `icon.py` draws `justsearch.ico` and `windows/side.bmp`, the picture beside the setup's first and last page.
  `notices.py` collects the licence texts and stops at a licence nobody has looked at.

## Ubuntu 24.04 and newer, amd64

```sh
packaging/linux/build.py <out folder>            # from a committed checkout
packaging/linux/trial.py <package.deb> <out> --image <Ubuntu's cloud image> --older <an earlier package.deb> \
  --docs <folder> --models <folder>
```

`build.py` compiles against Ubuntu 24.04's own libraries, unpacked into a cache folder, so that a newer building
computer does not leak its versions into the programs; it stops at a program that asks for a newer glibc.
`trial.py` installs the package with apt on a fresh copy of Ubuntu's official 24.04 image and checks each promise
there as an ordinary person, the window included. It has no graphics card and no GNOME session. The
package lies in `/usr/lib/justsearch-desktop`, adds a menu entry and the command `jsr`, and asks apt for the rest.

- **Change and removal.** The package's scripts (`linux/stop.sh`) end its own programs that still work, before and
  after their files go: an old program never works on with new ones. The index is safe to stop at any moment.
  After a power cut or a kill in the middle, apt may first ask for `sudo dpkg --configure -a`; then install again.
  JustSearch's own window offers **Finish** for that.
- **Updating itself.** `/usr/libexec/justsearch-renew` is the one program that works as root, started by the window's
  copy of `jsr` through `pkexec` with an action of its own that asks for the password each time. It reads the list, its
  signature and the package from standard input, checks them again in a folder only root can enter, refuses anything
  not newer (the same version only for a package left half done) and any time somebody's window is open, and lets apt install the file as a job of the system.
- **One permission.** Ubuntu 24.04 stops ordinary programs from shutting another one in, which is how iPhone photos,
  videos and a few kinds of recordings (WMA, AMR) are opened, and how recordings are played in the window. `linux/apparmor` gives that permission to our own programs and what they start, as
  the packages of Chrome and VS Code do for theirs. It is loaded after an installation, taken back at a removal and
  deleted by a purge. A system without AppArmor, or one that refuses the file, installs all the same.
- **Hashes.** Two builds of one commit are not identical bit for bit. Give out the hash of the file itself.
- **Homes.** A package never writes into anybody's home. Background updates belong to the person who turned them on;
  their entries carry `ConditionPathExists`, so they rest once the programs are gone and work again after the next
  installation. `jsr schedule off` or `jsr data delete` takes them away.
  The same goes for a person's connections to assistants and the keyboard shortcut. They would point at nothing, and
  apt cannot take them away: it works as root, for everybody. So before `sudo apt remove justsearch-desktop`, each
  person runs `jsr data delete`, which also deletes their settings and index. To keep those, run
  `jsr assistants disconnect claude` (or `claude-desktop`, `codex`, `copilot`), `jsr shortcut disable` and `jsr schedule off` instead.
