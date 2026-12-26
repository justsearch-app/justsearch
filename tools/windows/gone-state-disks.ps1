# Use one fresh temporary Work folder per sequence on the Windows checking machine.
# Volumes: attach A, then use first, away (detach A), empty (attach B), populated,
# and returned (detach B, attach A). A and B have different serials and use Drive.
# Cold walk: prepare on a second disk, restart Windows, then run cold before any
# command that enumerates that disk. Keep Work on the system disk.
param(
    [Parameter(Mandatory)][ValidateSet('first','away','empty','populated','returned','prepare','cold')]
    [string]$Case,
    [Parameter(Mandatory)][string]$Program,
    [Parameter(Mandatory)][string]$Work,
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z]:$')][string]$Drive
)
$ErrorActionPreference = 'Stop'
if ($Drive -eq $env:SystemDrive) { throw 'Use a disposable second disk.' }
$Program = (Resolve-Path -LiteralPath $Program).Path
$Work = [IO.Path]::GetFullPath($Work)
$Chosen = [IO.Path]::Combine("$Drive\", ('jsr-step4-' + (Split-Path -Leaf $Work)))
$Fact = Join-Path $Work 'disk-fixture.json'
$HomeDir = Join-Path $Work 'home'
$environment = @{
    HOME = $HomeDir
    USERPROFILE = $HomeDir
    XDG_CONFIG_HOME = (Join-Path $HomeDir 'config')
    XDG_DATA_HOME = (Join-Path $HomeDir 'data')
    XDG_STATE_HOME = (Join-Path $HomeDir 'state')
    APPDATA = (Join-Path $HomeDir 'config')
    LOCALAPPDATA = (Join-Path $HomeDir 'data')
}
function Need([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}
function Jsr([string[]]$Arguments) {
    $old = @{}
    foreach ($key in $environment.Keys) {
        $old[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $environment[$key])
    }
    try {
        $answer = & $Program @Arguments
        Need ($LASTEXITCODE -eq 0) "jsr $($Arguments -join ' ') exited $LASTEXITCODE"
        return $answer
    } finally {
        foreach ($key in $environment.Keys) {
            [Environment]::SetEnvironmentVariable($key, $old[$key])
        }
    }
}
function Look {
    $report = Jsr @('run', '--light') | Where-Object { $_ -like 'report *' }
    Need (@($report).Count -eq 1) 'Expected one run report.'
    return ($report.Substring(7) | ConvertFrom-Json)
}
function Check([string]$FileName, [string]$Text, [string]$Outcome) {
    $rows = @(Jsr @('list', 'mine') | ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.type -ne 'folder' })
    Need ($rows.Count -eq 1 -and $rows[0].path -eq $FileName) "Expected exactly $FileName"
    Need ((Jsr @('text', 'mine', $FileName)) -eq $Text) "Unexpected text for $FileName"
    $state = Jsr @('state', '--json') | ConvertFrom-Json
    Need ($state.folders.Count -eq 1 -and $state.folders[0].look -eq $Outcome) "Expected folder look $Outcome"
    Need ([bool]$state.folders[0].last_complete) 'Expected a last complete look time.'
    Jsr @('check', 'mine') | Out-Host
}
function Serial {
    $disk = Get-CimInstance -ClassName Win32_LogicalDisk -Filter "DeviceID='$Drive'"
    Need ([bool]$disk.VolumeSerialNumber) "No serial at $Drive"
    return $disk.VolumeSerialNumber
}
function Boot {
    return (Get-CimInstance -ClassName Win32_OperatingSystem).LastBootUpTime.ToUniversalTime().ToString('o')
}
function RawReads {
    $escaped = [regex]::Escape($Drive)
    $disk = @(Get-CimInstance -ClassName Win32_PerfRawData_PerfDisk_PhysicalDisk |
        Where-Object { $_.Name -match "(^| )$escaped( |$)" })
    Need ($disk.Count -eq 1) "Expected one physical disk counter for $Drive"
    return [uint64]$disk[0].DiskReadsPersec
}

if ($Case -in 'first','prepare') {
    Need (-not (Test-Path -LiteralPath $Work)) 'The test work folder already exists.'
    Need (-not (Test-Path -LiteralPath $Chosen)) 'The test source folder already exists.'
    New-Item -ItemType Directory -Path $HomeDir, $Chosen | Out-Null
    @{ serial = (Serial); boot = (Boot); drive = $Drive } |
        ConvertTo-Json -Compress | Set-Content -LiteralPath $Fact
    Jsr @('folders', 'add', $Chosen) | Out-Null
} else {
    $previous = Get-Content -LiteralPath $Fact -Raw | ConvertFrom-Json
    Need ($previous.drive -eq $Drive) 'Use the same drive letter as the first step.'
}

switch ($Case) {
    'first' {
        [IO.File]::WriteAllText((Join-Path $Chosen 'first.txt'), 'quokka on volume A')
        Look | Out-Null
        Check 'first.txt' 'quokka on volume A' 'complete'
    }
    'away' {
        Need (-not (Test-Path -LiteralPath "$Drive\" -ErrorAction SilentlyContinue)) "Detach the volume at $Drive"
        Look | Out-Null
        Check 'first.txt' 'quokka on volume A' 'not-seen'
    }
    'empty' {
        Need ((Serial) -ne $previous.serial) 'Attach a different volume under the same letter.'
        Need (-not (Test-Path -LiteralPath $Chosen)) 'Volume B must start without the chosen folder.'
        Look | Out-Null
        Check 'first.txt' 'quokka on volume A' 'not-seen'
    }
    'populated' {
        Need ((Serial) -ne $previous.serial) 'Keep volume B at the chosen letter.'
        New-Item -ItemType Directory -Path $Chosen | Out-Null
        [IO.File]::WriteAllText((Join-Path $Chosen 'second.txt'), 'wombat on volume B')
        Look | Out-Null
        Check 'second.txt' 'wombat on volume B' 'complete'
    }
    'returned' {
        Need ((Serial) -eq $previous.serial) 'Reattach volume A under the same letter.'
        $report = Look
        Need ($report.readers_run -eq 0) 'The returning volume should reuse its retained record.'
        Check 'first.txt' 'quokka on volume A' 'complete'
    }
    'prepare' {
        $fixedTime = [datetime]::SpecifyKind([datetime]'2020-01-01', 'Utc')
        for ($d = 0; $d -lt 100; $d++) {
            $directory = Join-Path $Chosen ('{0:000}' -f $d)
            New-Item -ItemType Directory -Path $directory | Out-Null
            for ($n = 0; $n -lt 1000; $n++) {
                $file = Join-Path $directory ('{0:000}.txt' -f $n)
                [IO.File]::WriteAllText($file, 'one short reading')
                [IO.File]::SetLastWriteTimeUtc($file, $fixedTime)
            }
        }
        Look | Out-Null
        $state = Jsr @('state', '--json') | ConvertFrom-Json
        Need ($state.files.listed -eq 100000) 'Expected 100,000 files before restarting.'
    }
    'cold' {
        Need ((Boot) -ne $previous.boot) 'Restart Windows after preparing the fixture.'
        $before = RawReads
        $report = Look
        $after = RawReads
        Need ($after -ge $before) 'The physical disk counter reset.'
        $reads = $after - $before
        Write-Output "Cold walk read $reads operations from $Drive"
        Need ($reads -le 10000) "Expected at most 10,000 disk reads, measured $reads"
        Need ($report.fingerprinted -eq 0 -and $report.readers_run -eq 0) 'The cold look reported changed work.'
        $log = Join-Path $HomeDir 'data\JustSearch\run\journal.log'
        Need ((Get-Content -LiteralPath $log -Tail 1) -match ' reason=nothing-to-do ') 'The cold run did not end as nothing-to-do.'
    }
}
Write-Output "Passed $Case"
