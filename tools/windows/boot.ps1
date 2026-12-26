# Baked into the base machine at C:\jsr\boot.ps1 by tools/windows.sh build; runs at each logon of
# the user tester. With a bundle disc (label JSRBUNDLE) it runs the bundle's guest.ps1; without
# one it reports itself ready on the serial port. Either way the machine then shuts down.
$id = (Get-Content -Path 'C:\jsr\build-id.txt' -Raw).Trim()
$cd = $null
for ($i = 0; $i -lt 30 -and -not $cd; $i++) {
    $cd = [System.IO.DriveInfo]::GetDrives() |
        Where-Object { $_.DriveType -eq 'CDRom' -and $_.IsReady -and $_.VolumeLabel -eq 'JSRBUNDLE' } |
        Select-Object -First 1
    if (-not $cd -and $i -lt 29) { Start-Sleep -Seconds 1 }
}
try {
    if ($cd) {
        & (Join-Path $cd.RootDirectory.FullName 'guest.ps1') -Root $cd.RootDirectory.FullName -BuildId $id
    } else {
        $port = New-Object System.IO.Ports.SerialPort 'COM1', 115200
        $port.Open()
        $port.WriteLine("JSR IDLE $id $env:USERNAME")
        $port.Close()
    }
} finally {
    shutdown.exe /s /t 0 /f
}
