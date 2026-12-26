$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
function Say([string]$state,[string]$note,[int]$code=0) {
  [Console]::WriteLine((@{status=$state;message=$note} | ConvertTo-Json -Compress))
  exit $code
}
try {
  $mode=$env:JSR_SHORTCUT_ACTION
  $target=[IO.Path]::GetFullPath($env:JSR_SHORTCUT_TARGET)
  $menu=[Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
  if([string]::IsNullOrWhiteSpace($menu) -or -not [IO.Directory]::Exists($menu)) { Say 'unavailable' 'Your Start menu folder was not found. Nothing was changed.' 1 }
  $path=[IO.Path]::Combine($menu,'JustSearch Keyboard.lnk')
  $tag='JustSearch Desktop keyboard shortcut (created by JustSearch)'
  $shell=New-Object -ComObject WScript.Shell
  function Read-Entry([string]$p) {
    if([IO.Directory]::Exists($p)) {return 'foreign'}
    if(-not [IO.File]::Exists($p)) {return $null}
    if(([IO.File]::GetAttributes($p) -band [IO.FileAttributes]::ReparsePoint) -ne 0) {return 'foreign'}
    $entry=$shell.CreateShortcut($p)
    if(-not [string]::Equals($entry.TargetPath,$target,[StringComparison]::OrdinalIgnoreCase) -or $entry.Arguments -ne '--installed' -or $entry.Description -ne $tag) {return 'foreign'}
    $keys=(($entry.Hotkey -split '\+') | ForEach-Object {$_.ToUpperInvariant()} | Sort-Object) -join '+'
    if($keys -eq '') {return 'keyless'}
    if($keys -ne 'ALT+CTRL+J') {return 'custom'}
    return 'ours'
  }
  $old=Read-Entry $path
  if($old -eq 'foreign' -or $old -eq 'custom') {Say 'custom' 'JustSearch Keyboard in the Start menu was changed by hand and is left alone. Choose the key in its Properties, under Shortcut key.'}
  if($mode -eq 'status') {
    if($old -eq 'ours') {Say 'registered' 'Ctrl+Alt+J opens JustSearch. If another program uses it already, choose another key in the Start menu: JustSearch Keyboard, Properties, Shortcut key.'}
    Say 'available' 'No key opens JustSearch yet.'
  }
  if($mode -eq 'disable') {
    if($null -eq $old) {Say 'absent' 'There was no shortcut. Nothing was changed.'}
    $saved=[IO.Path]::Combine($menu,('.justsearch-withdraw-'+[guid]::NewGuid().ToString('N')+'.lnk'))
    [IO.File]::Move($path,$saved)
    if((Read-Entry $saved) -ne $old) {
      if(-not [IO.File]::Exists($path)) {[IO.File]::Move($saved,$path);Say 'custom' 'The shortcut was changed while removing it. Its newer version was restored.' 1}
      Say 'custom' ('Two versions of the shortcut changed at once. Both were kept; recover the earlier version at '+$saved) 1
    }
    # Explorer forgets a key only when a link of the Start menu is saved without it; a link that is gone keeps it until the next sign-in.
    try {
      $s=$shell.CreateShortcut($saved);$s.Hotkey='';$s.Save()
      [IO.File]::Delete($saved)
    } catch {if([IO.File]::Exists($saved) -and -not [IO.File]::Exists($path)){[IO.File]::Move($saved,$path)};throw}
    Say 'disabled' 'Ctrl+Alt+J was removed.'
  }
  if($mode -ne 'enable'){Say 'unavailable' 'Unknown keyboard shortcut action.' 1}
  if($old -eq 'ours'){Say 'registered' 'Ctrl+Alt+J opens JustSearch already.'}
  if($null -eq $old) {
    $stage=[IO.Path]::Combine([IO.Path]::GetTempPath(),('justsearch-add-'+[guid]::NewGuid().ToString('N')+'.lnk'))
    try {
      $s=$shell.CreateShortcut($stage);$s.TargetPath=$target;$s.Arguments='--installed';$s.WorkingDirectory=[IO.Path]::GetDirectoryName($target);$s.Description=$tag;$s.WindowStyle=1
      # The program file has no icon of its own; without this the menu and the taskbar show a blank one.
      $icon=[IO.Path]::Combine($s.WorkingDirectory,'justsearch.ico');if([IO.File]::Exists($icon)){$s.IconLocation=$icon+',0'}
      $s.Save()
      if((Read-Entry $stage) -ne 'keyless') {Say 'unavailable' 'Windows did not take the shortcut. Nothing was changed.' 1}
      [IO.File]::Move($stage,$path)
    } finally {if([IO.File]::Exists($stage)){[IO.File]::Delete($stage)}}
  }
  # Explorer takes a key at once only when it is given to a link that lies in the Start menu already.
  $s=$shell.CreateShortcut($path);$s.Hotkey='CTRL+ALT+J';$s.Save()
  if((Read-Entry $path) -ne 'ours') {Say 'unavailable' 'The shortcut changed after saving; the current version was left alone.' 1}
  Say 'registered' 'Ctrl+Alt+J opens JustSearch. If another program uses it already, choose another key in the Start menu: JustSearch Keyboard, Properties, Shortcut key.'
} catch {Say 'unavailable' ('Windows refused the shortcut: '+$_.Exception.Message) 1}
