# The steps of trial.py inside the clean Windows machine, as its ordinary user. Every Check is a promise of the
# installer; the first broken one ends the trial. One line per observation goes to COM1.
param([string]$Root, [string]$BuildId)
$ErrorActionPreference = 'Stop'
$port = New-Object System.IO.Ports.SerialPort('COM1', 115200, 'None', 8, 'One'); $port.Open()
$utf8 = New-Object Text.UTF8Encoding($false); [Console]::OutputEncoding = $utf8; $OutputEncoding = $utf8
function Tell($key, $value) {
    $port.WriteLine("TRIAL $key " + [Convert]::ToBase64String($utf8.GetBytes((ConvertTo-Json -InputObject $value -Compress -Depth 9))))
}
function Shot($name) { Start-Sleep -Milliseconds 500; $port.WriteLine("SHOT $name"); Start-Sleep -Milliseconds 1200 }
function Check([bool]$holds, [string]$promise) { if (!$holds) { throw "broken: $promise" }; $script:held += $promise }
$held = @()
$scenario = (Get-Content (Join-Path $Root 'scenario.txt') -Raw).Trim()
$at = Join-Path $env:LOCALAPPDATA 'Programs\JustSearch Desktop'
$jsr = Join-Path $at 'jsr.exe'
$data = Join-Path $env:LOCALAPPDATA 'JustSearch Desktop'
$settings = Join-Path $env:APPDATA 'JustSearch Desktop'
$link = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\JustSearch Desktop.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\JustSearch Desktop'
$older = Join-Path $env:LOCALAPPDATA 'JustSearch'
$outside = Join-Path $env:USERPROFILE 'Outside'
$docs = Join-Path $env:USERPROFILE "Schule $([char]0xfc)ben"
$tasks = @("justsearch-desktop-light-$env:USERNAME", "justsearch-desktop-full-$env:USERNAME")

function Setup([string]$name = 'setup.exe') {
    $p = Start-Process (Join-Path $Root $name) -ArgumentList '/S' -PassThru; $null = $p.Handle
    if (!$p.WaitForExit(240000)) { throw "$name did not end" }
    return $p.ExitCode
}
function Uninstall([string]$more = '') {
    # The uninstaller goes on from a copy of itself; wait for that one too.
    $p = Start-Process (Join-Path $at 'uninstall.exe') -ArgumentList "/S $more".Trim() -PassThru -Wait; $quiet = 0
    # On a busy machine the copy can be there without a path yet: only a second of quiet is the end.
    for ($i = 0; $i -lt 400 -and $quiet -lt 5; $i++) {
        $left = @(Get-Process | Where-Object { $_.Name -match '^(Un|Un_.*|uninstall)$' -or ($_.Name -match '^jsr' -and $_.Path -like "$env:TEMP*") }).Count
        $quiet = if ($left) { 0 } else { $quiet + 1 }; Start-Sleep -Milliseconds 200
    }
}
# Plain `jsr`, as a person or an assistant types it: it must use the installed index without being told.
function J { $o = & $jsr @args 2>$null; if ($LASTEXITCODE -ne 0) { throw "jsr $args ended with $LASTEXITCODE" }; return ($o -join "`n") }
function Hits([string]$words, [string]$how = '--words') { return @((J search mine $words $how --all --json | ConvertFrom-Json).hits | ForEach-Object { $_.path }) }
# What the person chose. The number of changes goes up when a setup asks a working run to stop.
function Chosen { return (J folders --json | ConvertFrom-Json | Select-Object folders, working_set | ConvertTo-Json -Depth 9 -Compress) }
function Tree([string]$folder) {
    return (@(Get-ChildItem -LiteralPath $folder -Recurse -Force -File | Sort-Object FullName | ForEach-Object { "$($_.FullName) $((Get-FileHash -LiteralPath $_.FullName).Hash)" }) -join "`n")
}
function Whole {
    foreach ($line in Get-Content (Join-Path $at 'programs.txt')) {
        $hash, $name = $line -split '  ', 2
        if ((Get-FileHash -LiteralPath (Join-Path $at $name)).Hash -ne $hash) { return $false }
    }
    return $true
}
function TaskNames { return @(Get-ScheduledTask | Where-Object { $_.TaskName -like 'justsearch*' } | ForEach-Object { $_.TaskName }) }
function Installed {
    Check ((Test-Path $jsr) -and (Whole)) 'every installed file is the one that was built'
    Check (@(Get-ChildItem (Split-Path $at) | Where-Object { $_.Name -like 'JustSearch*' }).Count -eq 1) 'no unfinished folder is left beside the programs'
    $s = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    Check ($s.TargetPath -eq (Join-Path $at 'letter.exe') -and $s.Arguments -eq '--installed') 'the Start menu opens the installed window'
    Check ((Get-ItemProperty $key).DisplayName -eq 'JustSearch Desktop') 'Windows lists the program for removal'
}
# Windows gives a window that a script opened no keyboard; a person's click on it would. An Alt key lifts that. It also
# opens the window menu of whoever has the keyboard, and beside an open menu Windows brings nothing forward: Escape, to
# the menu alone, closes it.
function Front($w) {
    Add-Type -Namespace Trial -Name Desk -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint thread, byte[] told);'
    for ($i = 0; $i -lt 10 -and [Trial.Desk]::GetForegroundWindow() -ne $w.MainWindowHandle; $i++) {
        [System.Windows.Forms.SendKeys]::SendWait('%'); Start-Sleep -Milliseconds 100
        $told = New-Object byte[] 72; $told[0] = 72
        for ($j = 0; $j -lt 3 -and [Trial.Desk]::GetGUIThreadInfo(0, $told) -and $told[4] -band 4; $j++) { [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 100 }
        $null = (New-Object -ComObject WScript.Shell).AppActivate($w.Id); Start-Sleep -Milliseconds 400
    }
    Check ([Trial.Desk]::GetForegroundWindow() -eq $w.MainWindowHandle) 'the window has the keyboard'
}
function Open {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
    Start-Process explorer.exe "`"$link`""
    for ($i = 0; $i -lt 120; $i++) {
        Start-Sleep -Milliseconds 250
        $w = @(Get-Process letter -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }) | Select-Object -First 1
        if ($w) { Start-Sleep 3; $w = Get-Process -Id $w.Id; $null = $w.Handle; Front $w; $null = Until $w 'Feedback'; return $w }
    }
    Shot 'no-window'; throw 'no window appeared'
}
function Names($w) {
    $e = [System.Windows.Automation.AutomationElement]::FromHandle($w.MainWindowHandle)
    return (@($e.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) -join ' | ')
}
function Until($w, [string]$wanted) {
    for ($i = 0; $i -lt 40; $i++) { if ((Names $w) -match $wanted) { return $true }; Start-Sleep -Milliseconds 400 }
    return $false
}
function Keys([string]$k) { [System.Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds 300 }
function Press([string]$name) {
    for ($i = 0; $i -lt 40; $i++) {
        $e = [System.Windows.Automation.AutomationElement]::FromHandle($w.MainWindowHandle)
        $named = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)
        $button = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
        $b = $e.FindFirst('Descendants', (New-Object System.Windows.Automation.AndCondition($named, $button)))
        $how = $null
        if ($b -and $b.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$how)) { $how.Invoke(); return }
        # A button that opens a dialog is told to Windows as one that expands.
        if ($b -and $b.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$how)) { $how.Expand(); return }
        # A page of the settings is a tab.
        $tab = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::TabItem)
        $b = $e.FindFirst('Descendants', (New-Object System.Windows.Automation.AndCondition($named, $tab)))
        if ($b -and $b.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$how)) { $how.Select(); return }
        Start-Sleep -Milliseconds 300
    }
    Shot 'no-button'; throw "no button $name"
}
function Ask { Press 'Settings'; Press "Delete all JustSearch data$([char]0x2026)"; return (Until $w 'cannot be undone') }
# The message at the end of a deletion, shown by the window's program without its window.
function Boxes {
    $ids = @(Get-CimInstance Win32_Process -Filter "Name='letter.exe'" | Where-Object { $_.CommandLine -like '*--tell*' } | ForEach-Object { $_.ProcessId })
    return @(Get-Process letter -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.Id -and $_.MainWindowHandle -ne 0 })
}
# The first start opens in the Space "How it works", whose files are read by then.
function FirstStart { return (Until $w 'Choose your folders') -and (Until $w '1 Find a file') -and (Test-Path (Join-Path $data 'justsearch-place')) }
function Shut($w) { $null = $w.CloseMainWindow(); if (!$w.WaitForExit(12000)) { throw 'the window did not close' } }

# --- "update": a release on this machine, and what the window does with it.
$once = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce'
$record = Join-Path $settings 'updates.json'
$news = Join-Path $data 'run\update'
function Version { return (Get-ItemProperty $key -ErrorAction SilentlyContinue).Number }
# The comma keeps one process a list: alone it would have no Count.
function Waiter { return ,@(Get-CimInstance Win32_Process -Filter "Name='jsr.exe'" | Where-Object { $_.CommandLine -match 'programs"? +"?renew' }) }
function Entry { return (Get-ItemProperty $once -ErrorAction SilentlyContinue).'!JustSearch Desktop' }
function Within([int]$seconds, [scriptblock]$what) {
    for ($i = 0; $i -lt $seconds * 4; $i++) { if (& $what) { return $true }; Start-Sleep -Milliseconds 250 }
    return $false
}
function Serve {
    $script = @'
param($folder)
$l = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 8765); $l.Start()
while ($true) {
    $c = $l.AcceptTcpClient(); $s = $c.GetStream(); $r = New-Object IO.StreamReader($s)
    try {
        $path = ($r.ReadLine() -split ' ')[1]; while ($r.ReadLine()) { }
        $file = Join-Path $folder ([Uri]::UnescapeDataString($path.TrimStart('/')))
        $there = Test-Path -LiteralPath $file -PathType Leaf
        $bytes = if ($there) { [IO.File]::ReadAllBytes($file) } else { [byte[]]@() }
        $state = if ($there) { '200 OK' } else { '404 Not Found' }
        $head = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 $state`r`nContent-Length: $($bytes.Length)`r`nConnection: close`r`n`r`n")
        $s.Write($head, 0, $head.Length); $s.Write($bytes, 0, $bytes.Length); $s.Flush()
    } catch { } finally { $c.Close() }
}
'@
    $at = Join-Path $env:TEMP 'serve.ps1'; Set-Content $at $script
    $null = Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$at`"", "`"$(Join-Path $Root 'release')`""
    # Explorer, which starts the window from the menu, hears of a person's own variables at once.
    [Environment]::SetEnvironmentVariable('JUSTSEARCH_UPDATES_ADDRESS', 'http://127.0.0.1:8765/version.json', 'User'); Start-Sleep 2
}
function Again([int]$before) {
    $there = Within 150 { $script:w = @(Get-Process letter -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Id -ne $before }) | Select-Object -First 1; $script:w }
    if (!$there) { Shot 'not-again'; throw 'the window did not come back' }
    # Its first window can be another one for a moment.
    Start-Sleep 3; $script:w = Get-Process -Id $script:w.Id; $null = $script:w.Handle; $null = Until $script:w 'Feedback'
}
# The older version once more, which finds the newer one anew.
function Back {
    $code = Setup; if ($code) { Tell 'back' @{ exit = $code; version = (Version); waiters = (Waiter).Count } }
    Check ($code -eq 0 -and (Version) -eq '0.9.8.0') 'the older version is there again'
    if (Test-Path $record) {
        $was = Get-Content $record -Raw | ConvertFrom-Json
        foreach ($name in 'looked', 'asked', 'ended') { $was.PSObject.Properties.Remove($name) }
        [IO.File]::WriteAllText($record, ($was | ConvertTo-Json -Compress -Depth 9))
    }
}
function Ready { return (Within 90 { (Names $w) -match 'JustSearch 0\.9\.9 is ready' }) }
function Killed([bool]$waiterToo) {
    $id = $w.Id; Press 'Restart to update'
    $setup = $null; $clock.Restart()
    # The waiter goes while the setup still unpacks: finding it takes a second, in which a setup that is
    # further on would end, and the waiter would take the entry away again.
    if ($waiterToo) {
        while ($clock.Elapsed.TotalSeconds -lt 60 -and !((Entry) -and (Get-Process | Where-Object { $_.Path -like "$news\*" }))) { }
        (Waiter) | ForEach-Object { $null = cmd /c "taskkill /F /PID $($_.ProcessId) >nul 2>&1" }
    }
    while ($clock.Elapsed.TotalSeconds -lt 60 -and !(Test-Path "$at.new")) { }
    $setup = @(Get-Process | Where-Object { $_.Path -like "$news\*" }) | Select-Object -First 1
    $entry = [bool](Entry)
    if ($setup) { $null = cmd /c "taskkill /F /T /PID $($setup.Id) >nul 2>&1" }
    return @{ window = $id; killed = [bool]$setup; entry = $entry; waiters = (Waiter).Count; version = (Version); new = (Test-Path "$at.new") }
}

$mark = Join-Path $env:USERPROFILE 'trial-restarted'
try {
    if ($scenario -eq 'update' -and (Test-Path $mark)) {
        $stage, $kept, $held = [IO.File]::ReadAllLines($mark); $clock = [Diagnostics.Stopwatch]::StartNew(); Serve
        if ($stage -eq 'waiting') {
            Check ((Version) -eq '0.9.8.0' -and (Whole) -and !(Waiter).Count) 'restarting Windows beside the open window installs nothing'
            $w = Open; Check (Ready) 'and the update still waits'
            # The power goes between the two renames: nothing that repairs is left but the entry for the next sign-in.
            $cut = Killed $true; Tell 'power-cut' $cut
            Check ($cut.killed -and $cut.entry -and !$cut.waiters -and $cut.version -eq '0.9.8.0') 'before anything is exchanged the next sign-in is told to repair it'
            Start-Sleep 2; if (Test-Path $at) { if (Test-Path "$at.old") { Remove-Item "$at.old" -Recurse -Force }; Rename-Item $at "$(Split-Path $at -Leaf).old" }
            Tell 'gone' @{ programs = (Test-Path $jsr); entry = [bool](Entry); beside = @(Get-ChildItem (Split-Path $at) | ForEach-Object { $_.Name }) }
            Check (!(Test-Path $jsr) -and [bool](Entry)) 'the programs are gone from their place'
            [IO.File]::WriteAllLines($mark, [string[]](@('cut', $kept) + $held)); $port.Close(); shutdown.exe /r /t 0 /f; Start-Sleep 90
        }
        Check (Within 90 { (Test-Path $jsr) -and (Whole) }) 'after the sign-in the programs are back'
        Check (Within 30 { !(Entry) }) 'and nothing is started at the sign-in after that'
        $w = Open; Check (Ready) 'the window opens, and the update still waits'; Shot 'repaired'
        $id = $w.Id; Press 'Restart to update'; Again $id
        Check ((Version) -eq '0.9.9.0') 'which then goes through'; Installed
        Check ((Hits 'seaglass') -contains 'lantern.txt' -and (Chosen) -eq $kept) 'folders and index are as they were'
        Shot 'updated-after-all'; Shut $w
        Tell 'finished' $held
        return
    }
    if (Test-Path $mark) {
        $w = Open
        Keys '^l'; Keys 'seaglass'
        Check (Until $w 'lantern\.txt') 'after a restart of Windows the window finds the same file'
        Shot 'after-restart'; Shut $w
        Tell 'finished' $held
        return
    }
    $null = New-Item -ItemType Directory -Force $docs, $older, $outside
    Set-Content (Join-Path $older 'library.db') 'the older program'; Set-Content (Join-Path $outside 'thesis.txt') 'years of work'
    cmd /c mklink /J "$older\linked" "$outside" | Out-Null
    $before = Tree $older
    Copy-Item (Join-Path $Root 'docs\*') $docs
    Set-Content (Join-Path $docs 'lantern.txt') "The quiet harbour`nA seaglass lantern hung above the door.`nNobody lit it." -Encoding UTF8
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
    $runtime = @('msvcp140', 'msvcp140_1', 'vcruntime140', 'vcruntime140_1' | Where-Object { Test-Path "$env:windir\System32\$_.dll" })
    Tell 'machine' @{ windows = $BuildId; admin = $admin; runtimeInSystem = $runtime; home = $env:USERPROFILE }
    Check (!$admin -and !$runtime.Count) 'the machine is clean: no admin rights, no Visual C++ runtime'

    $first = if ($scenario -eq 'life') { 'older.exe' } else { 'setup.exe' }
    $clock = [Diagnostics.Stopwatch]::StartNew(); $code = Setup $first
    Tell 'setup' @{ exit = $code; seconds = $clock.Elapsed.TotalSeconds; mb = [int]((Get-ChildItem $at | Measure-Object Length -Sum).Sum / 1MB) }
    Check ($code -eq 0) 'the setup installs for an ordinary user'
    Installed
    if ($scenario -in 'window', 'beside') {
        # What a person does first: open it. Nothing has made its folders yet.
        $w = Open; Check (FirstStart) 'the first thing opened after installing is the window, with how it works'; Shot 'first-start'
        Keys '^l'; Keys 'umbrella'; Check (Until $w '2 Keep a file') 'its first exercise finds the missing file'; Shot 'first-exercise'
        Keys '^a'; Keys '{DEL}'; Press 'Choose your folders'; Check (Until $w 'Choose where to search') 'from there the way leads to the folders'; Shot 'first-folders'; Shut $w
    }
    $null = J folders add $docs
    $said = J run
    $words = @(Hits 'seaglass')
    if ($words -notcontains 'lantern.txt') { Tell 'first-run' @{ run = $said; hits = $words; state = (J state --json) } }
    Check ($words -contains 'lantern.txt') 'words are found after the first run'

    if ($scenario -eq 'models') {
        $place = Join-Path $data 'models'
        foreach ($folder in Get-ChildItem (Join-Path $Root 'models') -Directory) {
            $name = $folder.Name -replace '-[0-9a-f]+$', ''
            $missing = (cmd /c "`"$jsr`" models check $name 2>&1") -join ' '  # also makes the models place
            $null = New-Item -ItemType Directory -Force (Join-Path $place $folder.Name)
            Copy-Item (Join-Path $folder.FullName '*') (Join-Path $place $folder.Name) -Recurse -Force
            $big = Get-ChildItem (Join-Path $place $folder.Name) -Recurse -File | Sort-Object Length -Descending | Select-Object -First 1
            $big.IsReadOnly = $false
            $f = [IO.File]::Open($big.FullName, 'Open', 'ReadWrite'); $f.Position = [int]($big.Length / 2); $b = $f.ReadByte(); $f.Position--; $f.WriteByte($b -bxor 255); $f.Close()
            $said = (cmd /c "`"$jsr`" models check $name 2>&1") -join ' '; $bad = $LASTEXITCODE
            Copy-Item (Join-Path $folder.FullName '*') (Join-Path $place $folder.Name) -Recurse -Force
            $clock.Restart(); $good = (cmd /c "`"$jsr`" models check $name 2>&1") -join ' '; $ok = $LASTEXITCODE
            Tell "model-$name" @{ missing = $missing; damaged = $said.Trim(); exit = $ok; said = $good.Trim(); seconds = $clock.Elapsed.TotalSeconds }
            Check ($bad -ne 0 -and $said -match 'SHA-256') "a damaged $name is refused for its content"
            Check ($ok -eq 0) "$name works with only the files the setup brought"
        }
        $clock.Restart(); $null = J run; $files = (J state --json | ConvertFrom-Json).files
        Tell 'optional' @{ seconds = $clock.Elapsed.TotalSeconds; files = $files }
        $scan = Hits 'raccoons'; $meaning = Hits 'lamp beside the sea' '--meaning'
        Tell 'found' @{ scan = $scan; meaning = $meaning }
        Check ($files.waiting.recognition -eq 0 -and $files.waiting.vectors -eq 0) 'scans and meaning are finished'
        Check ($scan.Count -gt 0) 'a word that stands only in a scan is found'
        Check ($meaning -contains 'lantern.txt') 'a file is found by meaning, without its words'
    }
    if ($scenario -eq 'window') {
        $w = Open; Shot 'opened'
        Keys '^l'; Keys 'seaglass'
        Check (Until $w 'lantern\.txt') 'the window finds the file'
        Shot 'found'
        # Started again from the menu, with something else in front: the same window comes, with what stands in it.
        $other = Start-Process charmap.exe -PassThru; Start-Sleep 3; $other = Get-Process -Id $other.Id; Front $other; Shot 'other-in-front'
        $ahead = [Trial.Desk]::GetForegroundWindow() -eq $other.MainWindowHandle; $clock.Restart()
        Start-Process explorer.exe "`"$link`""
        while ($clock.Elapsed.TotalSeconds -lt 10 -and [Trial.Desk]::GetForegroundWindow() -ne $w.MainWindowHandle) { Start-Sleep -Milliseconds 100 }
        $front = [Trial.Desk]::GetForegroundWindow() -eq $w.MainWindowHandle; $took = $clock.Elapsed.TotalSeconds; Start-Sleep 5
        $open = @(Get-Process letter -ErrorAction SilentlyContinue)
        Tell 'second-start' @{ otherInFront = $ahead; cameToFront = $front; seconds = $took; programs = @($open | ForEach-Object { $_.Id }); first = $w.Id }
        Shot 'second-start'
        Check ($open.Count -eq 1 -and $open[0].Id -eq $w.Id -and (Names $w) -match 'lantern\.txt') 'a second start opens no second window and leaves the first as it is'
        Check ($ahead -and $front) 'and brings it to the front, past another program'
        $null = $other.CloseMainWindow(); Start-Sleep 1; Front $w; Keys '^l'
        Keys '{DOWN}'; Keys '{ENTER}'
        Check (Until $w 'Nobody lit it') 'the cited page opens in the window'
        Shot 'page'
        Check ((Setup) -eq 10) 'a setup beside the open window changes nothing and says why'
        Check (Whole) 'the programs stay whole'
        Shut $w
        Check ((Setup) -eq 0) 'the same setup works once the window is closed'
        # The real pages of the setup, up to the last one.
        $p = Start-Process (Join-Path $Root 'setup.exe') -PassThru; Start-Sleep 4; Shot 'setup-welcome'
        Add-Type -AssemblyName System.Windows.Forms; Keys '{ENTER}'
        # While it installs, no button takes the key; on the last page it opens the window.
        for ($i = 0; $i -lt 120 -and !(Get-Process letter -ErrorAction SilentlyContinue); $i++) {
            if ($i -ge 10 -and $i % 5 -eq 0) { Shot 'setup-ready'; Keys '{ENTER}' }
            Start-Sleep -Milliseconds 1000
        }
        Check (@(Get-Process letter -ErrorAction SilentlyContinue).Count -eq 1) 'the last page opens JustSearch'
        Start-Sleep 4; Get-Process letter | ForEach-Object { Shut $_ }
        Check (!(Test-Path (Join-Path $at 'Letter.profile'))) 'no second, portable index appears'
        # The page's process is gone, as after a crash: the window brings it back, and the keyboard with it.
        $w = Open; $page = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match '--type=renderer' -and $_.CommandLine -match 'JustSearch Desktop' })
        Check ($page.Count -eq 1) 'one process draws the page'; Stop-Process -Id $page[0].ProcessId -Force; Start-Sleep 5
        Keys '^l'; Keys 'seaglass'; Check (Until $w 'lantern\.txt') 'after the page was lost the window answers the keyboard, without a click'; Shot 'page-again'; Shut $w
        # The key for the whole system works from the moment it is switched on until it is switched off.
        $null = J shortcut enable; Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('^%j')
        for ($i = 0; $i -lt 40 -and !(Get-Process letter -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
        Check (@(Get-Process letter -ErrorAction SilentlyContinue).Count -eq 1) 'the key opens JustSearch at once'
        $icon = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'JustSearch Keyboard.lnk')).IconLocation
        Check ($icon -eq ((Join-Path $at 'justsearch.ico') + ',0')) 'and its entry carries the icon'
        Start-Sleep 5; Shot 'by-key'; Get-Process letter | ForEach-Object { Shut $_ }
        $null = J shortcut disable; Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('^%j'); Start-Sleep 6
        Check (!(Get-Process letter -ErrorAction SilentlyContinue)) 'and does nothing once it is switched off'
        # The same program on a Windows whose person reads German: it asks Windows for the language, nothing is set.
        $was = Get-WinUserLanguageList; $list = New-WinUserLanguageList de-DE; $list.Add('en-US'); Set-WinUserLanguageList $list -Force
        Tell 'languages' @{ told = ((reg.exe query 'HKCU\Control Panel\International\User Profile' /v Languages) -join ' ') }
        $w = Open; Check (Until $w 'Dateien durchsuchen') 'on a German Windows the window speaks German'; Shot 'german'
        Check ((Names $w) -notmatch 'Search your files') 'and no English is left beside it'
        Keys '^l'; Keys 'seaglass'; Check (Until $w 'lantern\.txt') 'and finds the same file'; Shot 'german-found'
        Shut $w; Set-WinUserLanguageList $was -Force
        $w = Open; Check (Until $w 'Search your files') 'back on an English Windows it speaks English again'; Shut $w
        Set-Content $mark 1; $port.Close(); shutdown.exe /r /t 0 /f; Start-Sleep 90
    }
    if ($scenario -eq 'life') {
        $null = J schedule on --on-battery
        Check ((TaskNames).Count -eq 2) 'background updates can be turned on'
        Set-Content (Join-Path $docs 'later.txt') 'A nightjar called after the window was closed.'
        $clock.Restart(); $null = schtasks.exe /Run /TN $tasks[0]
        while ($clock.Elapsed.TotalSeconds -lt 60 -and !((Hits 'nightjar') -contains 'later.txt')) { Start-Sleep -Milliseconds 500 }
        Tell 'scheduled' @{ seconds = $clock.Elapsed.TotalSeconds }
        Check ((Hits 'nightjar') -contains 'later.txt') 'a scheduled run finds a file changed while the window is closed'
        $ask = '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"trial","version":"1"}}}',
               '{"jsonrpc":"2.0","method":"notifications/initialized"}',
               '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"question":"nightjar"}}}'
        $answer = ($ask | & $jsr mcp 2>$null) -join "`n"
        Check ($answer -match 'later\.txt') 'the assistant command answers from the installed folder'

        # Enough small files that the update meets a working run; the scheduled one has to end first.
        # A scheduled run can come first at any moment; then this one leaves with 3 and is started once more.
        for ($try = 1; $try -le 5; $try++) {
            $clock.Restart(); while ($clock.Elapsed.TotalSeconds -lt 180 -and (J state --json | ConvertFrom-Json).run.lock_held) { Start-Sleep 1 }
            1..6000 | ForEach-Object { [IO.File]::WriteAllText((Join-Path $docs "n$_.txt"), "note $_ of round $try about finches and tides " * 40) }
            $worker = Start-Process (Join-Path $at 'jsr-run.exe') -ArgumentList '--installed', '--light' -PassThru; $null = $worker.Handle; Start-Sleep 2
            if (!$worker.HasExited -or $worker.ExitCode -ne 3) { break }
        }
        $index = (J state --json | ConvertFrom-Json).index
        $working = !$worker.HasExited; $kept = Chosen; $was = Get-Content (Join-Path $at 'programs.txt') -Raw; $clock.Restart()
        $code = Setup; $seconds = $clock.Elapsed.TotalSeconds; $null = $worker.WaitForExit(60000)
        Tell 'update' @{ exit = $code; seconds = $seconds; runWasWorking = $working; runExit = $worker.ExitCode; indexBefore = $index; indexAfter = (J state --json | ConvertFrom-Json).index; runsTold = ((J state --json | ConvertFrom-Json).runs | Select-Object -Last 2) }
        Check ($working -and $code -eq 0) 'an update meets a working run, lets it stop and goes through'
        Check ((Get-Content (Join-Path $at 'programs.txt') -Raw) -ne $was) 'the new programs are there'
        Installed
        Check ((Chosen) -eq $kept -and (Hits 'nightjar') -contains 'later.txt') 'folders and index survive the update'
        Check ((J schedule --json | ConvertFrom-Json).on -eq 'yes') 'background updates go on after the update'

        $deaths = @()
        foreach ($ms in 300, 900, 1500, 2200, 3000, 4000, 5200, 6500) {
            $name = if ($deaths.Count % 2) { 'setup.exe' } else { 'older.exe' }
            $p = Start-Process (Join-Path $Root $name) -ArgumentList '/S' -PassThru; Start-Sleep -Milliseconds $ms
            $alive = !$p.HasExited; if ($alive) { $null = cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1" }; Start-Sleep -Milliseconds 400
            $deaths += "$ms ms: killed=$alive whole=$(Whole) new=$(Test-Path "$at.new") old=$(Test-Path "$at.old")"
            Check ((Whole) -and (Hits 'nightjar') -contains 'later.txt') "programs work after a setup killed at $ms ms"
        }
        foreach ($stage in 'new', 'old') {
            $p = Start-Process (Join-Path $Root 'older.exe') -ArgumentList '/S' -PassThru; $null = $p.Handle
            while (!(Test-Path "$at.$stage") -and !$p.HasExited) { }
            $alive = !$p.HasExited; $null = cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1"; Start-Sleep -Milliseconds 400
            $deaths += "at .${stage}: killed=$alive programs=$(Test-Path $jsr) new=$(Test-Path "$at.new") old=$(Test-Path "$at.old")"
            Check ((Setup) -eq 0) "a setup after one killed while .$stage was there goes through"
            Installed
            Check ((Hits 'nightjar') -contains 'later.txt') 'and finds what was there'
        }
        Tell 'killed' $deaths

        # As from a pinned taskbar button: the program alone, without the shortcut's option.
        $link, $kept = (Join-Path $at 'letter.exe'), $link; $w = Open; $link = $kept
        Check (!(Test-Path (Join-Path $at 'Letter.profile'))) 'the window started by its program file alone uses the installed index'
        Shut $w

        $w = Open; Uninstall
        Check ((Test-Path $jsr) -and (TaskNames).Count -eq 2) 'uninstalling beside the open window changes nothing'
        Shut $w
        $choices = Tree $settings; Uninstall
        Tell 'uninstalled' @{ programs = (Test-Path $at); link = (Test-Path $link); entry = (Test-Path $key); tasks = @(TaskNames); data = (Test-Path (Join-Path $data 'indexes.json')); working = @(Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(Un|jsr|letter|uninstall)' } | ForEach-Object CommandLine) }
        Check (!(Test-Path $at) -and !(Test-Path $link) -and !(Test-Path $key) -and !(TaskNames).Count) 'uninstalling removes programs, Start menu entry, list entry and both tasks'
        Check ((Tree $settings).Split("`n").Count -eq $choices.Split("`n").Count -and (Test-Path (Join-Path $data 'indexes.json'))) 'settings and index stay'
        Check ((Setup) -eq 0) 'it can be installed again'
        Check ((Hits 'nightjar') -contains 'later.txt') 'and finds everything without reading again'

        # An uninstall cut short just before its end, beside somebody's own file.
        Set-Content (Join-Path $at 'mine.txt') 'mine'; Set-Content (Join-Path $at 'mine.dll') 'mine'
        Get-ChildItem $at -File | Where-Object { $_.Name -notin 'uninstall.exe', 'programs.txt', 'mine.txt', 'mine.dll' } | Remove-Item -Force
        Uninstall
        Check (!(Test-Path $link) -and !(Test-Path $key) -and !(Test-Path (Join-Path $at 'uninstall.exe')) -and (Get-Content (Join-Path $at 'mine.txt')) -eq 'mine') 'an uninstall that was cut short finishes on a second start'
        Check ((Setup) -eq 0 -and (Get-Content (Join-Path $at 'mine.txt')) -eq 'mine') 'a file of the person in the program folder stays and does not stop a new install'
        Remove-Item (Join-Path $at 'mine.txt'), (Join-Path $at 'mine.dll')

        # The data folder moved to another place, with a junction left behind.
        $null = J schedule on --on-battery; $moved = Join-Path $outside 'moved'
        Move-Item -LiteralPath $data $moved; $null = cmd /c mklink /J "$data" "$moved"; $there = Tree $moved
        Uninstall
        Check (!(Test-Path $at) -and !(TaskNames).Count -and !(Test-Path $key)) 'uninstalling works although the data folder is a junction'
        Check ((Tree $moved) -eq $there) 'and leaves what the junction leads to as it was'
    }
    if ($scenario -eq 'leave') {
        # Whatever holds the last steps of an uninstall back: no entry may be left that starts nothing.
        function Gone([string]$when) {
            if ((Test-Path $link) -or (Test-Path $key) -or (TaskNames).Count) {
                Tell 'left' @{ link = (Test-Path $link); entry = (Test-Path $key); tasks = @(TaskNames); inside = @(Get-ChildItem $at -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
                    running = @(Get-Process | Where-Object { $_.Path -and ($_.Path -like "$env:TEMP*" -or $_.Path -like "$at*") } | ForEach-Object { $_.Path }) }
            }
            Check (!(Test-Path $link) -and !(Test-Path $key) -and !(TaskNames).Count) "$when, no entry and no task is left"
            Check (!(Test-Path (Join-Path $at 'uninstall.exe')) -and !@(Get-ChildItem $at -Filter *.exe -ErrorAction SilentlyContinue).Count) 'and no program'
        }
        function Back { Check ((Setup) -eq 0) 'installing again works'; Installed; Check ((Hits 'seaglass') -contains 'lantern.txt') 'and finds what was there' }
        $null = J schedule on --on-battery
        $terminal = Start-Process cmd.exe -ArgumentList '/k' -WorkingDirectory $at -WindowStyle Hidden -PassThru; Start-Sleep 1
        Uninstall; Gone 'with a terminal standing in the program folder'
        Tell 'terminal' @{ folder = (Test-Path $at); inside = @(Get-ChildItem $at -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) }
        $null = cmd /c "taskkill /F /T /PID $($terminal.Id) >nul 2>&1"; Start-Sleep 1; Back
        foreach ($name in 'programs.txt', 'uninstall.exe', 'letter.exe') {
            # Held against changes: refused before anything goes. Held only against deletion: the rest goes.
            $reader = [IO.File]::Open((Join-Path $at $name), 'Open', 'Read', 'Read')
            Uninstall; Check ((Whole) -and (Test-Path $key) -and (Test-Path $link)) "with $name in use everything stays installed"
            $reader.Close()
            $reader = [IO.File]::Open((Join-Path $at $name), 'Open', 'Read', 'ReadWrite')
            Uninstall
            Tell "held-$name" @{ inside = @(Get-ChildItem $at -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }); entry = (Test-Path $key); link = (Test-Path $link) }
            Check ((Test-Path (Join-Path $at 'uninstall.exe')) -or (!(Test-Path $key) -and !(Test-Path $link))) "with $name held no entry is left that starts nothing"
            if ($name -ne 'letter.exe') { Check (!(Test-Path $key) -and !(Test-Path $link) -and !(Test-Path $jsr)) 'and the programs are gone' }
            $reader.Close()
            if (Test-Path $key) { Uninstall; Gone "once $name is free again" }
            Back
        }

        $cuts = @()
        foreach ($ms in 100, 700, 1400, 1900, 2000, 2100, 2200, 2400) {
            $null = Start-Process (Join-Path $at 'uninstall.exe') -ArgumentList '/S' -PassThru; Start-Sleep -Milliseconds $ms
            # A killed one can take a second to end, and its copy can be there without a path yet: until the setup's own
            # mark is gone the next one rightly says that a setup is running (14).
            $ended = 0; $names = @(); $free = 0; $clock = [Diagnostics.Stopwatch]::StartNew()
            while ($free -lt 5) {
                $ours = @(Get-Process | Where-Object { $_.Id -ne $PID -and ($_.Name -match '^(Un|Un_.*|uninstall)$' -or ($_.Path -and ($_.Path -like "$env:TEMP*" -or $_.Path -like "$at*"))) })
                $names += @($ours | ForEach-Object { "$($_.Name)$(if (!$_.Path) { ' without a path' })" }); $ended += $ours.Count
                $ours | Stop-Process -Force -ErrorAction SilentlyContinue
                $mark = $null; $taken = [Threading.Mutex]::TryOpenExisting('JustSearchDesktopSetup', [ref]$mark); if ($mark) { $mark.Dispose() }
                $free = if ($taken -or $ours.Count) { 0 } else { $free + 1 }
                if ($clock.Elapsed.TotalSeconds -gt 60) { throw "the killed uninstall did not end: $names" }
                Start-Sleep -Milliseconds 200
            }
            $entry = (Test-Path $key); $starts = Test-Path (Join-Path $at 'uninstall.exe')
            $cuts += "$ms ms: ended=$ended ($($names -join ', ')) after $([int]$clock.ElapsedMilliseconds) ms jsr=$(Test-Path $jsr) entry=$entry uninstaller=$starts"
            Tell 'cuts' $cuts; Check ($starts -or (!$entry -and !(Test-Path $link))) "an uninstall killed after $ms ms leaves no entry that starts nothing"
            if ($starts) { Uninstall; Gone 'after the second start' }
            Back
        }

        $fill = Join-Path $env:USERPROFILE 'fill.bin'; $drive = New-Object IO.DriveInfo 'C'
        $f = [IO.File]::Create($fill); $f.SetLength($drive.AvailableFreeSpace - 12MB); $f.Close()
        $free = $drive.AvailableFreeSpace; Uninstall
        Tell 'full' @{ freeMB = [int]($free / 1MB); entry = (Test-Path $key); inside = @(Get-ChildItem $at -Force -ErrorAction SilentlyContinue).Count }
        Check ($free -lt 20MB) 'the disk is full'
        Check ((Whole) -and (Test-Path $key)) 'on a full disk everything stays installed'
        # What a person reads then, and Retry once there is room.
        $null = Start-Process (Join-Path $at 'uninstall.exe'); Add-Type -AssemblyName System.Windows.Forms
        for ($i = 0; $i -lt 120 -and !($p = Get-Process | Where-Object { $_.Name -match '^Un(_.*)?$' -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1); $i++) { Start-Sleep -Milliseconds 250 }
        Start-Sleep 2; Front (Get-Process -Id $p.Id)
        Keys '{ENTER}'; Start-Sleep 1; Keys '{ENTER}'; Start-Sleep 6; Shot 'full-disk'
        Remove-Item $fill -Force; Keys '%r'
        for ($i = 0; $i -lt 60 -and (Test-Path $key); $i++) { Start-Sleep 1 }
        Start-Sleep 5; Shot 'full-disk-retried'
        Gone 'with Retry once there is room again'
    }
    if ($scenario -eq 'erase') {
        function Plant {
            # What an earlier format, a download and a person can have left, with a junction in each kind of folder.
            $null = cmd /c "`"$jsr`" models check bekko-a8m 2>&1"  # makes the models place
            $null = New-Item -ItemType Directory -Force (Join-Path $data 'models\bekko-a8m-0123abcd\onnx'), (Join-Path $data 'cache\view')
            Copy-Item (Join-Path $data 'index-1') (Join-Path $data 'index-2') -Recurse
            Set-Content (Join-Path $data 'models\bekko-a8m-0123abcd\onnx\model.onnx') 'model'
            $spots = 'index-1\run-00000000000000000000-x', 'index-2\pin-00000000000000000000', 'models\bekko-a8m-0123abcd\tokenizer.json', 'cache\view\storage', 'run\scratch'
            Remove-Item (Join-Path $data 'run\scratch') -Recurse -Force -ErrorAction SilentlyContinue
            foreach ($spot in $spots) { $null = cmd /c mklink /J "$(Join-Path $data $spot)" "$outside"; if (!(Test-Path (Join-Path $data "$spot\thesis.txt"))) { throw "no junction at $spot" } }
        }
        function Gone { return !(Test-Path $data) -and !(Test-Path $settings) -and !(TaskNames).Count }
        $null = J models; $null = J schedule on --on-battery; $papers = Tree $docs; $kept = Tree $outside
        $w = Open; Shut $w; Plant
        $w = Open
        $null = J data; & $jsr data delete | Out-Null
        Check ($LASTEXITCODE -eq 10 -and (Test-Path (Join-Path $data 'indexes.json'))) 'deleting beside the open window is refused'
        Check (Ask) 'the window says what goes and asks again'
        Shot 'delete-asked'; Check (Test-Path (Join-Path $data 'indexes.json')) 'nothing is deleted before the second choice'
        $clock.Restart(); Press 'Delete now'
        Check ($w.WaitForExit(15000)) 'the window closes'
        for ($i = 0; $i -lt 160 -and !(Gone); $i++) { Start-Sleep -Milliseconds 250 }
        Start-Sleep 2; Shot 'deleted'
        Tell 'window' @{ seconds = $clock.Elapsed.TotalSeconds; left = @(Get-ChildItem $data, $settings -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }) }
        Check (Gone) 'settings, index, models, history, window cache and both tasks are gone'
        $box = Boxes | Select-Object -First 1
        Check ($null -ne $box) 'a message says that it is done'
        $null = $box.CloseMainWindow(); Start-Sleep 1
        Check ((Tree $docs) -eq $papers -and (Tree $outside) -eq $kept) 'documents and what junctions lead to are unchanged'

        1..6000 | ForEach-Object { [IO.File]::WriteAllText((Join-Path $docs "n$_.txt"), "note $_ about finches and tides " * 40) }
        $null = J folders add $docs; $papers = Tree $docs
        $worker = Start-Process (Join-Path $at 'jsr-run.exe') -ArgumentList '--light' -PassThru; $null = $worker.Handle
        for ($i = 0; $i -lt 100 -and !(J state --json | ConvertFrom-Json).run.lock_held; $i++) { Start-Sleep -Milliseconds 100 }
        $busy = (J state --json | ConvertFrom-Json).run.lock_held -and !$worker.HasExited; $clock.Restart()
        $said = (& $jsr data delete) -join ' '; $code = $LASTEXITCODE
        Tell 'besideRun' @{ held = $busy; exit = $code; said = $said; seconds = $clock.Elapsed.TotalSeconds; runEnded = $worker.HasExited }
        Check ($busy -and $code -eq 0 -and (Gone)) 'a working run is let stop and then everything goes'

        # Another program holds one file, as a virus scanner or a backup can.
        $null = J folders add $docs; $null = J run
        $file = Get-ChildItem (Join-Path $data 'index-1') -File | Where-Object { $_.Name -like 'run-*' } | Select-Object -First 1
        $hold = [IO.File]::Open($file.FullName, 'Open', 'Read', 'None')
        Uninstall '/DATA'
        Check ((Whole) -and (Test-Path $file.FullName)) 'with a file that cannot be deleted the programs stay'
        $said = (& $jsr data delete) -join ' '; $code = $LASTEXITCODE
        Check ($code -eq 20 -and $said -match $file.Name) 'and the file is named'
        $hold.Close()
        $null = J folders add $docs; $null = J run; Check ((Hits 'seaglass') -contains 'lantern.txt') 'JustSearch starts as new beside it'

        Uninstall '/DATA'
        Tell 'uninstalled' @{ programs = (Test-Path $at); left = @(Get-ChildItem $data, $settings -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }) }
        Check ((Gone) -and !(Test-Path $at) -and !(Test-Path $link) -and !(Test-Path $key)) 'uninstalling with data leaves nothing of ours'
        Start-Sleep 320
        Check (Gone) 'and nothing comes back in the next five minutes'
        Check ((Tree $docs) -eq $papers -and (Tree $outside) -eq $kept) 'documents are unchanged after all of it'
    }
    if ($scenario -eq 'beside') {
        # Deleting beside files of a person's own, with a window opened again, and after the programs are gone.
        function Fresh { if (!(Test-Path (Join-Path $settings 'settings.json'))) { $null = J folders add $docs }; $null = J run; $null = cmd /c "`"$jsr`" models check bekko-a8m 2>&1" }
        function Whole-Data { return (Test-Path (Join-Path $data 'indexes.json')) -and (Test-Path (Join-Path $settings 'settings.json')) }
        Fresh; $diary = Join-Path $data 'models\backup-20261218\diary.txt'; $null = New-Item -ItemType Directory (Split-Path $diary); Set-Content $diary 'mine'
        $said = (& $jsr data delete) -join ' / '; Tell 'diary' @{ exit = $LASTEXITCODE; said = $said }
        Check ((Get-Content $diary) -eq 'mine' -and $said -match 'backup-20261218') 'a folder of a person in the models place stays and is named'
        Check (!(Whole-Data) -and !(Test-Path (Join-Path $data 'index-1'))) 'and the index and settings are gone'

        # Chosen for search by a hand edit, inside our own place.
        Fresh; $file = Join-Path $settings 'settings.json'; $text = [IO.File]::ReadAllText($file)
        $v = $text | ConvertFrom-Json; $v.folders[0].path = (Split-Path $diary); [IO.File]::WriteAllText($file, (ConvertTo-Json $v -Depth 9))
        $said = (& $jsr data delete) -join ' / '; $code = $LASTEXITCODE; Tell 'chosen' @{ exit = $code; said = $said }
        Check ($code -eq 20 -and (Whole-Data) -and (Get-Content $diary) -eq 'mine') 'a chosen folder inside our place stops the deletion as a whole'
        [IO.File]::WriteAllText($file, $text); Remove-Item (Split-Path $diary) -Recurse

        # The window asked for the deletion, a run holds it up, and the person opens JustSearch again.
        $w = Open; $hold = [IO.File]::Open((Join-Path $data 'run\run-lock'), 'Open', 'ReadWrite', 'ReadWrite, Delete'); $hold.Lock(0, 1000000)
        $null = Ask; Shot 'asked'; Press 'Delete now'; Check ($w.WaitForExit(15000)) 'the window closes'; Start-Sleep 6
        $w = Open; $hold.Unlock(0, 1000000); $hold.Close()
        for ($i = 0; $i -lt 100 -and !(Boxes).Count; $i++) { Start-Sleep -Milliseconds 250 }
        Shot 'opened-again'; Check ((Boxes).Count -eq 1) 'a message says what became of it'
        Check ((Whole-Data) -and (Hits 'seaglass') -contains 'lantern.txt') 'with the window open again nothing is deleted'
        (Boxes) | ForEach-Object { $null = $_.CloseMainWindow() }; Start-Sleep 1; Shut $w

        # Settings held by another program: told as what they are, and the window opens with them.
        $reader = [IO.File]::Open($file, 'Open', 'Read', 'Read')
        $said = (& $jsr data delete) -join ' / '; $code = $LASTEXITCODE; $reader.Close(); Tell 'settingsHeld' @{ exit = $code; said = $said }
        Check ($code -eq 20 -and $said -match 'settings\.json' -and $said -notmatch 'Another copy') 'held settings are named, and not as another copy'
        $w = Open; Shot 'after-held'; Shut $w

        # As on the first day, again and again: its threads must not get into each other's way.
        foreach ($n in 1..6) {
            $null = & $jsr data delete; Check ($LASTEXITCODE -eq 0 -and !(Test-Path $data) -and !(Test-Path $settings)) 'everything is gone'
            $w = Open; if ($n -eq 1) { Shot 'starts-as-new' }; Check (FirstStart) "JustSearch opens as new, time $n"; Shut $w
        }
        $null = J folders add $docs

        # What a person reads in the uninstaller.
        $null = J run; $names = 1..9 | ForEach-Object { Join-Path $settings "Pr$([char]0xfc)fungen und Notizen der Klasse $_ im zweiten Halbjahr.txt" }; $names | ForEach-Object { Set-Content $_ 'mine' }
        $null = Start-Process (Join-Path $at 'uninstall.exe') -ArgumentList '/DATA'; Start-Sleep 5; Shot 'uninstall-first'
        Keys '{ENTER}'; Start-Sleep 2; Shot 'uninstall-choice'; Keys '{ENTER}'; Start-Sleep 16; Shot 'uninstall-told'
        Keys '{ENTER}'; Start-Sleep 4; Shot 'uninstall-end'; Keys '{ENTER}'; Start-Sleep 2
        Check (!(Test-Path $at) -and !(Test-Path $key) -and !(Whole-Data)) 'uninstalled with the data'
        Check (@($names | Where-Object { Test-Path $_ }).Count -eq 9) 'but not the files that are a person''s own'
        $names | Remove-Item -Force

        # The programs are gone, deleted by hand, and the uninstaller is asked to delete the data.
        Check ((Setup) -eq 0) 'installing again works'; Fresh
        Get-ChildItem $at -File | Where-Object { $_.Name -notin 'uninstall.exe', 'programs.txt' } | Remove-Item -Force
        $null = Start-Process (Join-Path $at 'uninstall.exe') -ArgumentList '/DATA'; Start-Sleep 5
        Keys '{ENTER}'; Start-Sleep 2; Keys '{ENTER}'; Start-Sleep 5; Shot 'programs-gone'; Keys '{ENTER}'; Start-Sleep 2
        Check ((Whole-Data) -and (Test-Path $key)) 'without the programs the data is not deleted, and nothing claims it'
        Check ((Setup) -eq 0) 'the setup repairs that'; Uninstall '/DATA'
        Check (!(Test-Path $data) -and !(Test-Path $settings) -and !(Test-Path $at)) 'and then everything goes'
    }
    if ($scenario -eq 'update') {
        Serve; $kept = Chosen
        $w = Open; Check (Until $w 'Keep JustSearch up to date') 'it asks once whether to stay up to date'; Shot 'asked'
        Check (!(Test-Path $news)) 'and fetches nothing before the answer'
        Press 'Yes'; Check (Ready) 'the newer version is fetched by itself'; Shot 'ready'

        # Beside an assistant, which has its program open.
        $how = New-Object Diagnostics.ProcessStartInfo $jsr, 'mcp'; $how.UseShellExecute = $false; $how.RedirectStandardInput = $true; $how.RedirectStandardOutput = $true; $how.CreateNoWindow = $true
        $assistant = [Diagnostics.Process]::Start($how); Start-Sleep 2; $id = $w.Id
        Press 'Restart to update'; Again $id
        Check (Until $w 'using JustSearch|JustSearch is in use') 'beside an assistant the window comes back and says what to close'; Shot 'in-use'
        Check ((Version) -eq '0.9.8.0' -and (Whole) -and !$assistant.HasExited) 'nothing was changed and the assistant goes on'
        $assistant.StandardInput.Close(); Check ($assistant.WaitForExit(10000)) 'the assistant ends'
        $id = $w.Id; $clock.Restart(); Press 'Restart to update'; Again $id
        Tell 'restart' @{ seconds = $clock.Elapsed.TotalSeconds }
        Check ((Version) -eq '0.9.9.0') 'Restart installs the newer version and opens the window'; Shot 'updated'
        Installed
        Check ((Names $w) -notmatch 'is ready|Not updated') 'with nothing left to say'
        Check ((Hits 'seaglass') -contains 'lantern.txt' -and (Chosen) -eq $kept) 'folders and index are as they were'
        Check (!(Entry) -and (Within 20 { !(Test-Path $news) })) 'the package and the entry for the sign-in are gone'
        Shut $w; Start-Sleep 5; Check (!(Waiter).Count -and (Version) -eq '0.9.9.0') 'closing without anything newer only closes'

        Back; $w = Open; Check (Ready) 'the older version finds it again'; Shut $w
        Check (Within 120 { (Version) -eq '0.9.9.0' }) 'closing the window installs it'
        Start-Sleep 5; Check (!(Get-Process letter -ErrorAction SilentlyContinue)) 'and opens nothing'; Installed

        # The setup is killed while it works.
        foreach ($round in 1, 2) {
            Back; $w = Open; Check (Ready) 'it waits'; $cut = Killed $false; Again $cut.window
            Tell "killed-$round" @{ cut = $cut; version = (Version); whole = (Whole); entry = [bool](Entry) }
            Check ($cut.killed -and (Whole) -and !(Entry)) 'a killed setup leaves whole programs, put in order at once'
            Check (Until $w 'installation didn') 'and the window says that it did not work'; Shot "killed-$round"
            Shut $w; $null = Within 120 { !(Waiter).Count }
        }

        # Windows is restarted beside the open window.
        Back; $w = Open; Check (Ready) 'it waits'
        [IO.File]::WriteAllLines($mark, [string[]](@('waiting', $kept) + $held)); $port.Close(); shutdown.exe /r /t 0 /f; Start-Sleep 90
    }
    Check ((Tree $older) -eq $before -and (Get-Content (Join-Path $outside 'thesis.txt')) -eq 'years of work') 'the older JustSearch folder and what it links to are unchanged'
    Tell 'finished' $held
} catch {
    Shot 'failed'
    Tell 'failed' @{ why = $_.Exception.Message; line = $_.InvocationInfo.ScriptLineNumber; held = $held }
} finally {
    if ($port.IsOpen) { $port.Close() }
}
