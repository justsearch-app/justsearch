# Settings

This part owns the settings place and the settings change log. An absent file or an
absent `folders` key means no choice has been made. An explicit empty list chooses
zero folders. A file that cannot be read or uses a newer form is refused. A write
takes the change number supplied by its caller and checks it under the settings
writer lock. The JSON file is authoritative. The change log can have gaps.

The working set uses the current targets of chosen paths to group nested and duplicate
choices. It follows links as far as they can be read, up to 40 additional links after
the system's own resolution, to bound cycles. An inaccessible remainder uses its
spelling. Saved choices keep their spelling with final separators trimmed from
non-root paths.

The settings owner also handles opt-in assistant configuration transactions and the private desktop-key entry. Its file writes go through the shared OS file owner. Only the dedicated per-client recovery area, the selected assistant’s standard config, and the exact JustSearch keyboard entry can be published by those controls.
