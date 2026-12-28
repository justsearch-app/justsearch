# Runner transport

Owns at most one runner process with piped input and output. The caller supplies
the executable and argument list, frame limits, and deadlines. This part starts
the process, reads readiness, assigns consecutive request numbers starting at
one, and reads one length-prefixed reply per write. Both stage protocols put the
number at byte 4 in requests and byte 1 in replies. The calling stage checks the
meaning of each payload. Standard error is discarded.

Separate input and output workers keep the owner responsive to blocked pipes.
The owner accepts an answer after the whole write and reply complete within the
same deadline. The reader detects output between requests, including a frame
already buffered behind a reply. The recognition owner reaps a failed runner even while idle. The vector owner handles
a detected idle failure at its next exchange or on close. A frame exceeding the supplied protocol limit
is refused before reading its body. Body storage grows only as bytes arrive.

With `patient`, a passed deadline ends an exchange only when the process has used up its
processor time, did nothing for the idle time, or had the most time by the clock. The owner is
also asked every two seconds whether to stop (`Error::Stopped`, which says nothing about the
request).

Closing drops the input sender, reaps the process, and joins completed workers.
It reserves part of the closing deadline to end and reap a slow process. A killed process ends
only once it gets the processor again: `reap_for` lets the owner wait longer for that. A
process that may have survived is identified by command and PID. If a descendant
keeps a pipe open, the worker may outlive the deadline and releases its resources
when the pipe unblocks. Closing reports that cleanup failure. Drop aborts and
uses the same deadline. This part keeps no state on disk.
