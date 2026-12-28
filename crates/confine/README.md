# Windows document reader process

The workspace's native bindings are here. `src/memory.rs` is one call for Linux with
glibc, made once when the window starts: blocks of 8 MB and more go back to the system when
they are freed. By itself glibc raises that size after the first large file and then keeps
such blocks for each thread. `src/native.rs` starts the confined processes. Callers give the absolute
program, reader arguments, a small environment and an already open file or pipe.
The caller owns the deadline, framing and bounds. Dropping the process closes
its private job, including on abrupt parent exit. Setup errors return to the
caller before admitting input. No external program or OCR runner uses this API.

With the feature `page`, `src/page.rs` watches the processes of the window's own
web view: how long the drawing one has worked, its memory, and ending it when a file
holds it. It asks the web view which processes are its own and touches no other.

With the feature `media`, `src/media.rs` reads the pictures and the sound of a video or recording through the
system's own media parts (Media Foundation), for the helper that plays one. Only a confined process
calls it: these parts decode what a stranger wrote.

## Admission

The parent requests a less privileged AppContainer (LPAC) with zero
capabilities and starts the process suspended. It checks membership in its
private job and queries the primary token. The helper also checks its own
process token before parsing. An ordinary desktop invocation of the internal
helper protocol relays to a new confined child. An ordinary AppContainer
is refused.

The helper that plays a file (`Rights::Media`) gets five capabilities of Windows by name, without which its media parts
do not load or take seconds to begin: `registryRead`, `lpacCom`, `lpacMedia`, `lpacAppExperience`
and `lpacIdentityServices`. None of them opens a file, a folder or the network: tried on Windows 11
(27 December 2026) with a file and a folder of the person, a write, an address in the network and
one on the computer, all refused. It may use 4 GB of memory. Document readers get no capability.

[TokenIsAppContainer](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ne-winnt-token_information_class)
must be set. To check the LPAC opt-out, the launcher duplicates the primary
token at identification level and calls
[AccessCheck](https://learn.microsoft.com/en-us/windows/win32/api/securitybaseapi/nf-securitybaseapi-accesscheck)
on two in-memory security descriptors. Both allow Everyone to read. With a
second grant to ALL RESTRICTED APPLICATION PACKAGES (S-1-15-2-2) the read
must succeed. Changing just that grant to ALL APPLICATION PACKAGES
(S-1-15-2-1) must produce a successful check denying the read. A failed
API call, inconsistent mask or missing positive control aborts the launch.
The duplicate is never applied to a thread. No file permissions change.

This tests the effective access distinction. Windows does not promise a
version-independent LPAC flag query. In particular,
`TokenIsLessPrivilegedAppContainer` can return error 87 on Windows 11.
The same admission criteria apply to Windows 10 22H2 and Windows 11.
If launch policy, profile setup or confirmation fails, the document waits
for another run. Older and managed systems receive no weaker fallback.

## Profile storage and removal

Windows may require a registered AppContainer to prepare a token and redirect
the profile and temporary directories. The fixed profile
`JustSearch.DocumentReader.1` belongs to the current user. Windows owns its
registration, registry storage and folder under
`%LOCALAPPDATA%\Packages\JustSearch.DocumentReader.1`. There is no per-file,
per-index or per-process registration. A launch asks Windows to create it only
where it is missing: while Windows creates a profile, also one that exists,
other programs cannot start a reader under it for a moment, and then try again
for about a second. Reader code stores no documents, cache,
executables or settings there. Granting access to a program by changing its ACL
or copying it to a writable profile is outside this launcher.

Close all JustSearch programs and stop scheduled runs before removal. In Windows
PowerShell as that user, run the following once. Zero means success. Windows
recreates the profile on a subsequent reading. This only removes the dedicated
containers, including any contents of their own storage.

What plays a video or recording runs under a second profile of the same kind,
`JustSearch.Player.1`. Windows lets processes of one profile open each other: so
a player that a film took over reaches no document that is being read, and no
reader borrows a player's rights.

```powershell
Add-Type -Name ReaderProfile -Namespace JustSearch -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("userenv.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode, ExactSpelling=true)]
public static extern int DeleteAppContainerProfile(string name);
'@
[JustSearch.ReaderProfile]::DeleteAppContainerProfile("JustSearch.DocumentReader.1")
[JustSearch.ReaderProfile]::DeleteAppContainerProfile("JustSearch.Player.1")
```

This boundary reduces user rights. The OS still provides system resources
permitted to LPAC, private package storage and any resources separately granted
to that SID. The account must not grant this profile more access or exempt it
from network isolation. Workers of the same identity share the profile.
AppContainer does not validate the contents of a reply. The parent still has
to limit, correlate and check it. A streaming process sees all requests sent to
that process. The fresh reader inherits a read-only input from the caller.
Concurrent reader launches each use an explicit handle list. An unrelated
program started with unrestricted handle inheritance in the same parent could
inherit a temporary standard handle during CreateProcessW.

API references for [launching an AppContainer](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer),
[creating the profile](https://learn.microsoft.com/en-us/windows/win32/api/userenv/nf-userenv-createappcontainerprofile),
[process attributes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute)
and [token information](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ne-winnt-token_information_class).
