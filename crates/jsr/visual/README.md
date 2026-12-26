# Letter visual replay

A local development tool for the Letter window. It renders the exact checked-in HTML, CSS, JS and fonts in a real WebKitGTK window. It feeds a tiny invented search and reader sequence to the existing front-end entry point, so slow answers and late images arrive when the case needs them. Nothing in this directory is embedded in the application or reachable through its native window.

On Linux, use a private X11 display with Python 3, PyGObject, GTK 3, WebKitGTK 4.1, and ImageMagick's `import`. Start in the repository root:

```sh
res=$(mktemp -d)
xvfb-run -a -s '-screen 0 1280x900x24 -nolisten tcp' \
  python3 -IB crates/jsr/visual/replay.py crates/jsr/src/bin/letter "$res/normal"
xvfb-run -a -s '-screen 0 1280x900x24 -nolisten tcp' \
  python3 -IB crates/jsr/visual/replay.py crates/jsr/src/bin/letter "$res/reduced" --reduced-motion
```

The output path must not exist. You can point the runner at the assets of a previous checkout without changing the replay (use a new empty output path). The GTK setting is changed only in the replay process; it never changes the desktop's preferences. The ephemeral webview serves only the given assets from memory and blocks navigation and external content. Run it on trusted Letter source, not a downloaded webpage.

Each run saves labelled screenshots and a structured `report.json`; a red case or incomplete run returns nonzero. The cases look at tangible things: a late thumbnail cannot occupy any list space; the text-led list remains next to a cited PDF on wide screens and the reader sits beneath its row on narrow ones; previous results remain visible but have no active file actions; stale replies and composing never open a file; withdrawing scope clears visible information and footer hints; an unchanged action keeps keyboard focus; that specific pair of lines is marked, without showing unchanged text as a difference on insertions; amounts remain in their matching sentences at compact/larger size; and decorative movement stops when the operating system requests reduced motion. The reader cases also assert that a full path still belongs to each displayed source, that the reduced chrome gives room to the document, and that compact comparison can use the two named source buttons without repeating their labels or covering the reading with a scope notice. The images use an invented answer and a placeholder *fixture* pixel, not a real document preview.

This is not a screenshot similarity score, a frame-timing benchmark or a substitute for using the native Linux and Windows application with real synthetic files. Compare the saved shots and follow an actual search through reading and opening the chosen original before delivering visual changes.

## The shared parts on one page

`node crates/jsr/visual/parts.cjs <out.html>` puts every shared part of the window on one page, in every state, made from the files as they are now: values, buttons, signs, menus, news, the words of an item, and the whole window with invented results and cards. Open it in any browser. Its switches are light, dark, larger text and less movement; they are also in the address (`?dark&larger&calm`), so that a picture can be taken of each. `checks/parts.cjs` makes the page too, so that it can't fall behind.
