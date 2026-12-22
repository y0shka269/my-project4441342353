# Haven visible diagnostic launcher (Windows PowerShell 5.1 compatible).
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$AppDirectory = Split-Path -Parent $MyInvocation.MyCommand.Path
$ClientExe = Join-Path $AppDirectory 'Haven.Client.exe'
$HostExe = Join-Path $AppDirectory 'haven-host.exe'
if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    $ClientLogPath = Join-Path $env:LOCALAPPDATA 'Haven\logs\haven-client.log'
}
elseif (-not [string]::IsNullOrWhiteSpace($env:TEMP)) {
    $ClientLogPath = Join-Path $env:TEMP 'Haven\logs\haven-client.log'
}
else {
    $ClientLogPath = $null
}
$script:LogPath = $null
$script:LaunchStarted = Get-Date
$script:LogWriteWarningShown = $false

function Initialize-LauncherLog {
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        $candidates += (Join-Path $env:LOCALAPPDATA 'Haven\logs')
    }
    if (-not [string]::IsNullOrWhiteSpace($env:TEMP)) {
        $candidates += (Join-Path $env:TEMP 'Haven\logs')
    }

    foreach ($directory in $candidates) {
        try {
            New-Item -ItemType Directory -Path $directory -Force | Out-Null
            $candidate = Join-Path $directory 'haven-launcher.log'
            [System.IO.File]::AppendAllText(
                $candidate,
                "`r`n===== Haven launch session $(Get-Date -Format o) =====`r`n",
                ([System.Text.UTF8Encoding]::new($false))
            )
            $script:LogPath = $candidate
            return
        }
        catch {
            Write-Host ("Could not create log in {0}: {1}" -f $directory, $_.Exception.Message) -ForegroundColor Yellow
        }
    }
}

function Write-LauncherLog {
    param(
        [Parameter(Mandatory = $true)][string]$Message,
        [ConsoleColor]$Color = [ConsoleColor]::Gray
    )

    $line = '[{0}] {1}' -f (Get-Date -Format o), $Message
    try { Write-Host $line -ForegroundColor $Color } catch { }

    if ($script:LogPath) {
        try {
            [System.IO.File]::AppendAllText(
                $script:LogPath,
                $line + [Environment]::NewLine,
                ([System.Text.UTF8Encoding]::new($false))
            )
        }
        catch {
            if (-not $script:LogWriteWarningShown) {
                $script:LogWriteWarningShown = $true
                Write-Host ("WARNING: cannot write launcher log: {0}" -f $_.Exception.Message) -ForegroundColor Yellow
            }
        }
    }
}

function Show-LogTail {
    param([string]$Path, [int]$Lines = 35, [string]$Title = 'Log')
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        Write-Host ("{0}: file not found: {1}" -f $Title, $Path) -ForegroundColor DarkYellow
        return
    }
    Write-Host "`r`n--- $Title ($Path), last $Lines lines ---" -ForegroundColor Cyan
    try {
        Get-Content -LiteralPath $Path -Tail $Lines -ErrorAction Stop | ForEach-Object { Write-Host $_ }
    }
    catch {
        Write-Host ("Could not read log: {0}" -f $_.Exception.Message) -ForegroundColor Yellow
    }
}

function Show-RecentApplicationEvents {
    Write-Host "`r`n--- Recent Windows application errors ---" -ForegroundColor Cyan
    try {
        $events = @(
            Get-WinEvent -FilterHashtable @{
                LogName = 'Application'
                StartTime = $script:LaunchStarted.AddMinutes(-2)
            } -MaxEvents 60 -ErrorAction Stop |
            Where-Object {
                $_.LevelDisplayName -eq 'Error' -and
                ($_.ProviderName -match 'Application Error|\.NET Runtime|Windows Error Reporting|SideBySide' -or
                 $_.Message -match 'Haven\.Client|Microsoft\.UI\.Xaml|WindowsAppRuntime')
            } |
            Select-Object -First 8
        )
        if ($events.Count -eq 0) {
            Write-Host 'No matching Application event errors were found.' -ForegroundColor DarkGray
        }
        else {
            foreach ($event in $events) {
                Write-Host ('[{0}] {1} (Event {2})' -f $event.TimeCreated, $event.ProviderName, $event.Id) -ForegroundColor Yellow
                if ($event.Message) { Write-Host $event.Message }
                Write-Host ''
            }
        }
    }
    catch {
        Write-Host ("Windows event log could not be read: {0}" -f $_.Exception.Message) -ForegroundColor DarkYellow
    }
}

Initialize-LauncherLog
Write-Host ''
Write-Host '============================================================' -ForegroundColor DarkCyan
Write-Host ' HAVEN — DIAGNOSTIC STARTUP' -ForegroundColor Cyan
Write-Host '============================================================' -ForegroundColor DarkCyan
Write-LauncherLog 'Launch request received.' Cyan
Write-LauncherLog ("Launcher directory: {0}" -f $AppDirectory)
Write-LauncherLog ("Windows: {0}; build: {1}; 64-bit OS: {2}" -f [Environment]::OSVersion.Version, [Environment]::OSVersion.Version.Build, [Environment]::Is64BitOperatingSystem)
Write-LauncherLog ("PowerShell: {0}; executable: {1}" -f $PSVersionTable.PSVersion, (Get-Process -Id $PID).Path)
Write-LauncherLog ("User: {0}; LOCALAPPDATA: {1}" -f [Environment]::UserName, $env:LOCALAPPDATA)
if ($script:LogPath) {
    Write-LauncherLog ("Launcher log: {0}" -f $script:LogPath) Green
}
else {
    Write-Host 'WARNING: cannot create a log file; diagnostics will be shown in this window only.' -ForegroundColor Yellow
}

try {
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'Haven requires 64-bit Windows 10 (build 19041) or newer.'
    }
    if ([Environment]::OSVersion.Version.Build -lt 19041) {
        throw ("Windows build {0} is too old. Haven requires build 19041 or newer." -f [Environment]::OSVersion.Version.Build)
    }

    Write-LauncherLog ("Looking for client: {0}" -f $ClientExe)
    if (-not (Test-Path -LiteralPath $ClientExe -PathType Leaf)) {
        $nearby = @(Get-ChildItem -LiteralPath $AppDirectory -Filter 'Haven*' -File -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name)
        throw ("Haven.Client.exe was not found in the launcher's folder.`r`nFolder: {0}`r`nNearby files: {1}`r`nKeep the complete Haven-Portable folder together and rebuild." -f $AppDirectory, ($nearby -join ', '))
    }

    $client = Get-Item -LiteralPath $ClientExe
    if ($client.Length -le 0) {
        throw ("Client EXE is empty: {0}" -f $ClientExe)
    }
    Write-LauncherLog ("Client found: {0}; size: {1} bytes; modified: {2}" -f $ClientExe, $client.Length, $client.LastWriteTime.ToString('o')) Green

    if (Test-Path -LiteralPath $HostExe -PathType Leaf) {
        $hostItem = Get-Item -LiteralPath $HostExe
        Write-LauncherLog ("Host found: {0}; size: {1} bytes" -f $HostExe, $hostItem.Length) Green
    }
    else {
        Write-LauncherLog ("WARNING: haven-host.exe is missing: {0}. The client may open without server controls." -f $HostExe) Yellow
    }

    Set-Location -LiteralPath $AppDirectory
    Write-LauncherLog 'Starting Haven.Client.exe...' Cyan
    $process = Start-Process -FilePath $ClientExe -WorkingDirectory $AppDirectory -PassThru -ErrorAction Stop
    Write-LauncherLog ("Windows created client process. PID={0}" -f $process.Id) Green

    for ($i = 0; $i -lt 10; $i++) {
        Start-Sleep -Seconds 1
        $process.Refresh()
        if ($process.HasExited) { break }
    }

    $process.Refresh()
    if ($process.HasExited) {
        $code = $process.ExitCode
        Write-LauncherLog ("Client exited during the first 10 seconds. ExitCode={0}" -f $code) Red
        throw ("Haven.Client.exe closed during startup. Exit code: {0}. The client log and Windows Application events are shown below." -f $code)
    }

    # App.OnLaunched catches some WinUI failures and keeps the process alive to show a dialog.
    # Detect those failures from the client log instead of treating any living process as success.
    if ($ClientLogPath -and (Test-Path -LiteralPath $ClientLogPath -PathType Leaf)) {
        $clientLogItem = Get-Item -LiteralPath $ClientLogPath
        if ($clientLogItem.LastWriteTime -ge $script:LaunchStarted) {
            $recentClientText = (Get-Content -LiteralPath $ClientLogPath -Tail 160 -ErrorAction SilentlyContinue) -join "`n"
            if ($recentClientText -match '(?i)(Startup failed\.|MainWindow\.InitializeComponent failed\.|App\.InitializeComponent failed\.)') {
                Write-LauncherLog 'Client log contains a startup failure from this launch session.' Red
                throw 'The Haven process is still alive, but its own diagnostic log records a startup failure. See the client log excerpt below.'
            }
        }
    }

    Write-LauncherLog ("Client process is still running after 10 seconds. PID={0}" -f $process.Id) Green
    Write-Host ''
    Write-Host 'Haven process is running. Look for its window on the taskbar.' -ForegroundColor Green
    Write-Host 'This diagnostic PowerShell window will remain open so startup messages are not lost.' -ForegroundColor DarkGray
    Write-Host ("To close this console, type: exit   (this does not close Haven) ") -ForegroundColor DarkGray
}
catch {
    $message = $_.Exception.Message
    Write-LauncherLog ('LAUNCH FAILED: ' + $message) Red
    Write-Host ''
    Write-Host 'Haven did not start correctly. Diagnostic details follow.' -ForegroundColor Red
    if ($script:LogPath) { Write-Host ("Launcher log: {0}" -f $script:LogPath) -ForegroundColor Yellow }
    Write-Host ("Client log: {0}" -f $ClientLogPath) -ForegroundColor Yellow
    Show-LogTail -Path $ClientLogPath -Lines 45 -Title 'Haven Client log'
    if ($script:LogPath) { Show-LogTail -Path $script:LogPath -Lines 35 -Title 'Haven Launcher log' }
    Show-RecentApplicationEvents
    Write-Host ''
    Write-Host 'Copy the red error and the diagnostic text above into the ChatGPT conversation.' -ForegroundColor Cyan
    Write-Host 'Do not close this window until you have copied the text.' -ForegroundColor Yellow
    try { [void](Read-Host 'Press Enter after copying the diagnostics') } catch { }
}
