# update

Whether a release is the maintainer's, and which of its files belongs to this system. It reads no
file, asks no server and installs nothing; the window and the helper on Ubuntu that works as root
each ask it for themselves.

A release carries `version.json` and `version.json.sig`. The signature is Ed25519, in Base64, over
the line `JustSearch release list 1` with its line feed, followed by the list's exact bytes.
`release-key.txt` holds the public half of the key. While it is empty no list is believed.

```json
{"version": "0.9.2", "changes": {"en": "…", "de": "…"}, "again_before": null,
 "files": {"windows-x64": {"name": "…", "size": 1, "sha256": "…"}, "ubuntu-amd64": {…}}}
```

It promises:

* Without a fitting signature nothing of the list is given out.
* What the list says in a way that isn't understood makes it unusable, not harmless: an
  `again_before` that can't be read is never taken for "nothing is read again".
* A package is its size and its SHA-256, both. Its name can't lead out of a folder.
* `Keys::trial`, another key for trying things out, exists only in debug builds and with the feature `trial`,
  which the package builds refuse for a release.
* The helper `justsearch-renew` never puts an older version in place, nor the same one unless the package was
  left half done.
