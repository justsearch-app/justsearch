# Runs inside the Windows machine from the bundle disc, started by C:\jsr\boot.ps1 as the user
# tester. Copies the bundle's tree to the same path under C:\, runs each test program and sends
# everything back as JSR lines on COM1 (tools/windows.py reads them). Output bytes travel base64.
param([string]$Root, [string]$BuildId)
$ErrorActionPreference = 'Stop'
$port = New-Object System.IO.Ports.SerialPort 'COM1', 115200
$port.WriteTimeout = 60000
$port.Open()
function Say([string]$text) { $port.WriteLine($text) }
function Send([string]$tag, [string]$file, [int]$cap) {
    $bytes = [byte[]]@()
    if (Test-Path -LiteralPath $file) { $bytes = [System.IO.File]::ReadAllBytes($file) }
    if ($bytes.Length -gt $cap) {
        Say "$tag CUT $($bytes.Length)"
        $bytes = $bytes[($bytes.Length - $cap)..($bytes.Length - 1)]
    }
    $text = [Convert]::ToBase64String($bytes)
    for ($i = 0; $i -lt $text.Length; $i += 3000) {
        Say "$tag $($text.Substring($i, [Math]::Min(3000, $text.Length - $i)))"
    }
}
try {
    $run = Get-Content -LiteralPath (Join-Path $Root 'run.txt')
    $number, $limit, $cap = $run[0], [int]$run[1], [int]$run[2]
    Say "JSR START $number $BuildId $env:USERNAME"
    # A fresh copy of the base machine has neither; a run that left them was not thrown away.
    $used = Join-Path $env:LOCALAPPDATA 'jsr-used'
    $tops = @(Get-ChildItem -LiteralPath (Join-Path $Root 'tree') -Directory | ForEach-Object { "C:\$($_.Name)" })
    $stale = @(@($used) + $tops | Where-Object { Test-Path -LiteralPath $_ })
    if ($stale.Count -gt 0) { Say "JSR STALE $($stale -join ' ')" }
    Set-Content -LiteralPath $used -Value $number
    # Each top folder on its own: tester may create folders under C:\ but not change C:\ itself;
    # no retries, so a refused copy ends the run at once instead of waiting.
    foreach ($top in $tops) {
        robocopy (Join-Path (Join-Path $Root 'tree') (Split-Path -Leaf $top)) $top /E /R:0 /W:0 /COPY:D /DCOPY:D /NFL /NDL /NJH /NJS /NP | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "robocopy to $top failed with $LASTEXITCODE" }
        Get-ChildItem -LiteralPath $top -Recurse -File | ForEach-Object { $_.IsReadOnly = $false }
    }
    Say "JSR COPIED $number"
    $work = Join-Path $env:TEMP 'jsr-run-outputs'
    New-Item -ItemType Directory -Force -Path $work | Out-Null
    $programs = Get-Content -LiteralPath (Join-Path $Root 'programs.tsv')
    foreach ($line in $programs) {
        $index, $exePath, $dirPath = $line.Split("`t")
        $exe = 'C:' + $exePath.Replace('/', '\')
        $dir = 'C:' + $dirPath.Replace('/', '\')
        $skips = @(Get-Content -LiteralPath (Join-Path $Root "skip/$index.txt") | Where-Object { $_ })
        $runArgs = @('--exact')
        foreach ($s in $skips) { $runArgs += '--skip'; $runArgs += $s }
        $steps = [ordered]@{ LIST = @('--list'); IGNORED = @('--list', '--ignored'); RUN = $runArgs }
        foreach ($tag in $steps.Keys) {
            $arguments = $steps[$tag]
            $out = Join-Path $work "$index-$tag.out"
            $err = Join-Path $work "$index-$tag.err"
            $params = @{ FilePath = $exe; WorkingDirectory = $dir; PassThru = $true; NoNewWindow = $true
                         RedirectStandardOutput = $out; RedirectStandardError = $err }
            $params.ArgumentList = $arguments
            $status = ''
            try {
                $p = Start-Process @params
                $null = $p.Handle
                if ($p.WaitForExit($limit * 1000)) { $p.WaitForExit(); $status = "$($p.ExitCode)" }
                else { taskkill.exe /T /F /PID $p.Id | Out-Null; $status = 'timeout' }
            } catch { $status = 'nostart'; Set-Content -LiteralPath $err -Value "$_" }
            Say "JSR $tag $index $status"
            if ($tag -eq 'RUN') {
                # Every result line comes back even when the whole output is cut to its last bytes.
                $lines = Join-Path $work "$index-$tag.lines"
                @(Select-String -LiteralPath $out -Pattern '^test ' | ForEach-Object { $_.Line }) |
                    Set-Content -LiteralPath $lines -Encoding UTF8
                Send "JSR $tag-LINES $index" $lines 16MB
                Send "JSR $tag-OUT $index" $out $cap
            } else {
                Send "JSR $tag-OUT $index" $out 16MB
            }
            Send "JSR $tag-ERR $index" $err $cap
        }
    }
    Say "JSR END $number $($programs.Count)"
} catch {
    Say "JSR ERROR $($_ -replace '\r?\n', ' ')"
} finally {
    $port.Close()
}
