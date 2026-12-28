#![cfg(windows)]
#![allow(clippy::unwrap_used)]
//! A file OneDrive keeps in step carries Windows' mark for places with a meaning of their own,
//! as links do, and is no link: it lies where it is, and is opened as any other. The test makes
//! such a file and folder with the interface of Windows that OneDrive uses.
use std::{fs, os::windows::fs::MetadataExt, process::Command};

const KEEP_IN_STEP: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class Cloud {
  [StructLayout(LayoutKind.Sequential)] public struct Registration {
    public uint Size; public IntPtr Name, Version, Root; public uint RootLength;
    public IntPtr File; public uint FileLength; public Guid Provider; }
  [StructLayout(LayoutKind.Sequential)] public struct Policies {
    public uint Size; public ushort Hydration, HydrationMore, Population, PopulationMore;
    public uint InSync, HardLink, Placeholder; }
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfRegisterSyncRoot(
    string path, ref Registration r, ref Policies p, uint flags);
  [DllImport("cldapi.dll")] static extern int CfConvertToPlaceholder(
    SafeFileHandle file, byte[] id, uint length, uint flags, IntPtr usn, IntPtr overlapped);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern
    SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint how,
    uint flags, IntPtr template);
  public static void Register(string root) {
    var r = new Registration(); r.Size = (uint)Marshal.SizeOf(r);
    r.Name = Marshal.StringToHGlobalUni("Invented"); r.Version = Marshal.StringToHGlobalUni("1");
    r.Provider = new Guid("5d0b3a52-7a0e-4f0e-9a53-1f6a4b8c2d11");
    var p = new Policies(); p.Size = (uint)Marshal.SizeOf(p); p.Hydration = 2; p.Population = 2;
    Marshal.ThrowExceptionForHR(CfRegisterSyncRoot(root, ref r, ref p, 0));
  }
  public static void Convert(string path) {
    using (var h = CreateFileW(path, 0x40000000, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero)) {
      if (h.IsInvalid) throw new System.ComponentModel.Win32Exception();
      var id = new byte[] { 1 };
      Marshal.ThrowExceptionForHR(CfConvertToPlaceholder(h, id, 1, 1, IntPtr.Zero, IntPtr.Zero));
    }
  }
}
'@
[Cloud]::Register($env:JSR_TEST_ROOT)
[Cloud]::Convert("$env:JSR_TEST_ROOT\Papers\letter.txt")
[Cloud]::Convert("$env:JSR_TEST_ROOT\Papers")
"#;

#[test]
fn a_file_onedrive_keeps_in_step_is_no_link() {
    let root = std::env::temp_dir().join(format!("jsr-cloud-{}", std::process::id()));
    let folder = root.join("Papers");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("letter.txt");
    fs::write(&file, "The rent is due.").unwrap();
    let made = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", KEEP_IN_STEP])
        .env("JSR_TEST_ROOT", &root)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{said}");
    for (path, folder) in [(&file, false), (&folder, true)] {
        let meta = fs::symlink_metadata(path).unwrap();
        let marks = meta.file_attributes();
        println!("{} {marks:#x}", path.display());
        assert!(marks & 0x400 != 0, "nothing to tell apart: {marks:#x}");
        assert_eq!(meta.is_dir(), folder);
        assert_eq!(meta.is_file(), !folder);
        assert!(!jsr_sys::leads_elsewhere(&meta));
        assert!(!jsr_sys::windows_directory_unavailable(marks));
        assert!(folder || !jsr_sys::windows_file_unavailable(marks));
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "The rent is due.");
    // A junction is one, though it carries the same mark.
    let way = root.with_extension("way");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&way, &folder])
        .output()
        .unwrap();
    assert!(made.status.success());
    assert!(jsr_sys::leads_elsewhere(
        &fs::symlink_metadata(&way).unwrap()
    ));
    fs::remove_dir(&way).unwrap();
    let _ = fs::remove_dir_all(&root);
}
