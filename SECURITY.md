# Security

## Report a weakness

Please [report it privately](https://github.com/justsearch-app/justsearch/security/advisories/new)
on GitHub, not on the issue page, where everybody can read it. Without a GitHub account, use
**Feedback** in the window. Name your system and the version, which stands in the name of the file you
installed, and say what somebody could do with the weakness and how to repeat it. If a file causes it,
send an invented one, never your own private files.

One person maintains JustSearch, so there is no fixed time for an answer.

## Versions

Repairs go into the newest version on the
[download page](https://github.com/justsearch-app/justsearch/releases). JustSearch does not look
for updates by itself. The former Java program (0.3.6 and older) gets no more repairs.

## What we want to know above all

- A file, mail or web page that makes JustSearch run something, read other files, change files
  or go online. The built-in readers work in processes of their own, which are kept from your other
  files and the network. The programs that recognise text, pictures and speech get only pixels, sound
  or text, but are not shut in this way.
- Text in an index that comes from outside the chosen folders.
- Another account, not an administrator, that can read the index in its usual place.
- Anything JustSearch sends without your press on a button or your command, apart from its answers to
  an assistant you connected.
- An assistant that can do more through JustSearch than search and read what is indexed, see its state,
  and gather files in a Space and show it.
- A setup file or package that does something other than install JustSearch.

## Already known

- The index is not encrypted. Whoever can read your disk, or runs programs under your account, can
  read it.
- What was read from a folder you later leave out is no longer found, but stays in the index until
  you delete all JustSearch data.
- Somebody who can swap files or links in a chosen folder while it is being read may get another file
  read, above all on Windows.
- What a connected assistant asks for can reach its provider.
