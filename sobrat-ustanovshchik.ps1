$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$exitCode = 0
# Opt out of .NET CLI usage telemetry and first-run welcome/certificate prompts for this build process only.
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
$env:DOTNET_NOLOGO = '1'
$env:DOTNET_SKIP_FIRST_TIME_EXPERIENCE = '1'
$env:DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE = 'true'
# This unpackaged WinUI project uses NuGet packages, not .NET workloads; the full VS MSBuild resolver otherwise probes a missing workload locator SDK.
$env:MSBuildEnableWorkloadResolver = 'false'

function Find-Exe($name, $paths) {
    $command = Get-Command $name -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($path in $paths) {
        if ($path -and (Test-Path $path -PathType Leaf)) { return $path }
    }
    return $null
}

$wingetCommand = Get-Command winget.exe -ErrorAction SilentlyContinue
$wingetPath = if ($wingetCommand) { $wingetCommand.Source } else { $null }

function Install-WithWinget([string]$PackageId, [string]$Override = $null) {
    if (-not $wingetPath) {
        throw "winget is required to install $PackageId. Install/update App Installer from Microsoft Store, then run this builder again."
    }
    Write-Host "Installing $PackageId with Windows Package Manager..." -ForegroundColor Yellow
    $arguments = @('install', '--id', $PackageId, '--exact', '--accept-package-agreements', '--accept-source-agreements', '--silent')
    if (-not [string]::IsNullOrWhiteSpace($Override)) { $arguments += @('--override', $Override) }
    & $wingetPath @arguments
    if ($LASTEXITCODE -ne 0) { throw "winget failed to install $PackageId (exit $LASTEXITCODE)." }
}

function Find-ISCC {
    $pf86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    $paths = @(
        (Join-Path $pf86 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Inno Setup 6\ISCC.exe')
    )
    $found = Find-Exe 'ISCC.exe' $paths
    if ($found) { return $found }
    $registryKeys = @(
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($key in $registryKeys) {
        foreach ($app in (Get-ItemProperty $key -ErrorAction SilentlyContinue)) {
            if ($app.DisplayName -match 'Inno Setup' -and $app.InstallLocation) {
                $candidate = Join-Path $app.InstallLocation 'ISCC.exe'
                if (Test-Path $candidate -PathType Leaf) { return $candidate }
            }
        }
    }
    return $null
}

try {
    $project = $PSScriptRoot
    $projectMarker = Join-Path $project 'client\Haven.Client.csproj'
    if (-not (Test-Path $projectMarker -PathType Leaf)) {
        $nestedProject = Get-ChildItem -Path $PSScriptRoot -Directory -Force -ErrorAction SilentlyContinue |
            Where-Object { Test-Path (Join-Path $_.FullName 'client\Haven.Client.csproj') -PathType Leaf } |
            Select-Object -First 1
        if ($nestedProject) { $project = $nestedProject.FullName; $projectMarker = Join-Path $project 'client\Haven.Client.csproj' }
    }
    if (-not (Test-Path $projectMarker -PathType Leaf)) {
        throw 'Полный проект не найден рядом со сборщиком. Распакуй весь ZIP и запусти BAT из папки, где находятся Cargo.toml внутри host, client, installer и host\\src.'
    }
    $clientProject = $projectMarker
    $installerScript = Join-Path $project 'installer\Haven.iss'
    $releaseHost = Join-Path $project 'host\target\release\haven-host.exe'
    $publishDir = Join-Path $project 'client\bin\x64\Release\net8.0-windows10.0.19041.0\win-x64\publish'

    Write-Host 'Haven native WinUI 3 builder for Windows 10/11 x64' -ForegroundColor Cyan
    Write-Host 'The first build may install Rust, .NET 8 SDK, Visual Studio C++ Build Tools, Inno Setup and NuGet packages.'
    if ($wingetPath) { Write-Host "Windows Package Manager: $wingetPath" -ForegroundColor DarkGray }
    else { Write-Host 'winget not found; already-installed tools can still be used.' -ForegroundColor Yellow }

    $cargo = Find-Exe 'cargo.exe' @("$HOME\.cargo\bin\cargo.exe")
    if (-not $cargo) {
        Write-Host 'Rust not found; installing the stable toolchain...'
        $rustup = Join-Path $env:TEMP 'rustup-init.exe'
        Invoke-WebRequest 'https://win.rustup.rs/x86_64' -OutFile $rustup
        $process = Start-Process $rustup -ArgumentList @('-y', '--profile', 'minimal', '--default-toolchain', 'stable') -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw 'Rust installation failed.' }
        $env:PATH = "$HOME\.cargo\bin;$env:PATH"
        $cargo = Find-Exe 'cargo.exe' @("$HOME\.cargo\bin\cargo.exe")
        if (-not $cargo) { throw 'Rust was installed but cargo.exe could not be found.' }
    } else {
        Write-Host 'Rust toolchain found; skipping installation.' -ForegroundColor Green
    }
    # Expose cargo through PATH so the temporary ASCII cmd file does not embed a user path with Cyrillic characters.
    $env:PATH = "$(Split-Path $cargo);$env:PATH"

    $dotnet = Find-Exe 'dotnet.exe' @("$env:ProgramFiles\dotnet\dotnet.exe", "${env:ProgramFiles(x86)}\dotnet\dotnet.exe")
    $hasNet8 = $false
    if ($dotnet) {
        $installedSdks = & $dotnet --list-sdks
        $hasNet8 = [bool]($installedSdks | Where-Object { $_ -match '^8\.' })
    }
    if (-not $hasNet8) {
        Install-WithWinget -PackageId 'Microsoft.DotNet.SDK.8'
        $dotnet = Find-Exe 'dotnet.exe' @("$env:ProgramFiles\dotnet\dotnet.exe", "${env:ProgramFiles(x86)}\dotnet\dotnet.exe")
        if (-not $dotnet) { throw '.NET SDK was installed but dotnet.exe could not be found.' }
        $env:PATH = "$(Split-Path $dotnet);$env:PATH"
        $installedSdks = & $dotnet --list-sdks
        if (-not ($installedSdks | Where-Object { $_ -match '^8\.' })) { throw '.NET 8 SDK is not visible after installation; restart Windows and retry.' }
    } else {
        Write-Host '.NET 8 SDK found; skipping installation.' -ForegroundColor Green
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vcRequirement = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
    function Find-VsWithVC {
        if (-not (Test-Path $vswhere -PathType Leaf)) { return $null }
        $instances = @(& $vswhere -all -products '*' -requires $vcRequirement -property installationPath 2>$null)
        foreach ($instance in $instances) {
            if ([string]::IsNullOrWhiteSpace($instance)) { continue }
            $candidateVcvars = Join-Path $instance 'VC\Auxiliary\Build\vcvars64.bat'
            $candidateMsbuild = Join-Path $instance 'MSBuild\Current\Bin\MSBuild.exe'
            if ((Test-Path $candidateVcvars -PathType Leaf) -and (Test-Path $candidateMsbuild -PathType Leaf)) { return $instance }
        }
        return $null
    }

    $vs = Find-VsWithVC
    if (-not $vs) {
        $existingInstances = if (Test-Path $vswhere -PathType Leaf) { @(& $vswhere -all -products '*' -property installationPath 2>$null) } else { @() }
        $existingVs = $existingInstances | Where-Object { -not [string]::IsNullOrWhiteSpace($_) } | Select-Object -First 1
        $vsInstaller = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\setup.exe'

        if ($existingVs -and (Test-Path $vsInstaller -PathType Leaf)) {
            Write-Host 'Visual Studio is installed but its C++ x64 workload is missing; adding the required workload...' -ForegroundColor Yellow
            $modifyArgs = 'modify --installPath "' + $existingVs + '" --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --norestart'
            $modifyProcess = Start-Process -FilePath $vsInstaller -ArgumentList $modifyArgs -Wait -PassThru
            if ($modifyProcess.ExitCode -ne 0) { throw "Visual Studio C++ workload installation failed (exit $($modifyProcess.ExitCode)). Restart Windows if the installer requested it, then rerun." }
        } else {
            $vsOverride = '--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
            Install-WithWinget -PackageId 'Microsoft.VisualStudio.2022.BuildTools' -Override $vsOverride
        }

        $vs = Find-VsWithVC
        if (-not $vs) { throw 'Visual Studio C++ x64 tools were not detected after installation. Restart Windows and run the builder again.' }
    }

    $vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
    $msbuild = Join-Path $vs 'MSBuild\Current\Bin\MSBuild.exe'
    Write-Host "Using Visual Studio C++ x64 toolchain at $vs." -ForegroundColor Green

    $iscc = Find-ISCC
    if (-not $iscc) {
        Write-Host 'Inno Setup 6 not found; installing it with winget...'
        Install-WithWinget -PackageId 'JRSoftware.InnoSetup'
        $iscc = Find-ISCC
        if (-not $iscc) { throw 'Inno Setup was installed but ISCC.exe could not be located.' }
    } else {
        Write-Host "Inno Setup found at $iscc; skipping installation." -ForegroundColor Green
    }

    if (-not (Test-Path $clientProject -PathType Leaf)) { throw "WinUI project is missing: $clientProject" }
    if (-not (Test-Path $installerScript -PathType Leaf)) { throw "Inno Setup script is missing: $installerScript" }

    Write-Host 'Building the standalone Haven Host (Rust, x64)...' -ForegroundColor Cyan
    $cmdFile = Join-Path $env:TEMP 'haven-build-host.cmd'
    $env:HAVEN_VCVARS = $vcvars
    @(
        '@echo off',
        'chcp 65001 >nul',
        'call "%HAVEN_VCVARS%"',
        'if errorlevel 1 exit /b %errorlevel%',
        'cargo.exe build --release --locked --bin haven-host',
        'exit /b %errorlevel%'
    ) | Set-Content -Encoding ASCII $cmdFile
    try {
        Push-Location (Join-Path $project 'host')
        try {
            & $env:ComSpec /d /c "`"$cmdFile`""
            if ($LASTEXITCODE -ne 0) { throw 'Rust Host build failed.' }
        } finally { Pop-Location }
    } finally {
        Remove-Item $cmdFile -Force -ErrorAction SilentlyContinue
        Remove-Item Env:\HAVEN_VCVARS -ErrorAction SilentlyContinue
    }
    if (-not (Test-Path $releaseHost -PathType Leaf)) { throw "Host executable was not produced: $releaseHost" }

    Write-Host 'Publishing Haven Client through .NET SDK MSBuild (WinUI 3, self-contained, win-x64)...' -ForegroundColor Cyan
    Write-Host 'Using .NET SDK MSBuild so Windows App SDK tasks can run in the .NET task host.' -ForegroundColor DarkGray
    Write-Host '.NET CLI telemetry and first-run notices are disabled for this build.' -ForegroundColor DarkGray
    $logsDir = Join-Path $project 'logs'
    New-Item -ItemType Directory -Path $logsDir -Force | Out-Null
    $publishLog = Join-Path $logsDir 'winui-publish.log'
    $compilerLog = Join-Path $logsDir 'xaml-compiler.log'
    $inputCopy = Join-Path $logsDir 'xaml-input.json'
    $outputCopy = Join-Path $logsDir 'xaml-output.json'
    Remove-Item $publishLog, $compilerLog, $inputCopy, $outputCopy, (Join-Path $logsDir 'winui-publish.binlog') -Force -ErrorAction SilentlyContinue
    function Limit-LogFile([string]$Path, [int]$MaxBytes) {
        if (-not (Test-Path $Path -PathType Leaf)) { return }
        $bytes = [System.IO.File]::ReadAllBytes($Path)
        if ($bytes.Length -le $MaxBytes) { return }
        $headBytes = [int][Math]::Min(1048576, [Math]::Floor($MaxBytes / 4))
        $tailBytes = [int]($MaxBytes - $headBytes - 256)
        # Keep UTF-16 log chunks aligned to code units when PowerShell produced a Unicode file.
        if ($bytes.Length -ge 2 -and $bytes[0] -eq 255 -and $bytes[1] -eq 254) { $headBytes -= ($headBytes % 2); $tailBytes -= ($tailBytes % 2) }
        $head = New-Object byte[] $headBytes
        [Array]::Copy($bytes, 0, $head, 0, $headBytes)
        $tail = New-Object byte[] $tailBytes
        [Array]::Copy($bytes, $bytes.Length - $tailBytes, $tail, 0, $tailBytes)
        $markerText = "`r`n...[truncated to keep diagnostic bundle below size limit; tail contains final errors]...`r`n"
        if ($bytes.Length -ge 2 -and $bytes[0] -eq 255 -and $bytes[1] -eq 254) { $marker = [System.Text.Encoding]::Unicode.GetBytes($markerText) }
        else { $marker = [System.Text.Encoding]::UTF8.GetBytes($markerText) }
        $result = New-Object byte[] ($head.Length + $marker.Length + $tail.Length)
        [Array]::Copy($head, 0, $result, 0, $head.Length)
        [Array]::Copy($marker, 0, $result, $head.Length, $marker.Length)
        [Array]::Copy($tail, 0, $result, $head.Length + $marker.Length, $tail.Length)
        [System.IO.File]::WriteAllBytes($Path, $result)
    }
    Remove-Item (Join-Path $project 'client\bin') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $project 'client\obj') -Recurse -Force -ErrorAction SilentlyContinue
    $publishArgs = @($clientProject, '/restore', '/t:Publish', '/nologo', '/m', '/verbosity:diag', '/p:Configuration=Release', '/p:Platform=x64', '/p:RuntimeIdentifier=win-x64', '/p:SelfContained=true')
    Push-Location $project
    try {
        $selectedSdk = & $dotnet --version
        Write-Host "Using pinned .NET SDK $selectedSdk from global.json." -ForegroundColor DarkGray
        if (-not $selectedSdk.StartsWith('8.')) { throw "Expected .NET 8 SDK from global.json, but selected $selectedSdk." }
        $sdkRoot = Join-Path (Split-Path $dotnet) "sdk\$selectedSdk"
        $env:MSBuildSDKsPath = Join-Path $sdkRoot 'Sdks'
        if (-not (Test-Path (Join-Path $env:MSBuildSDKsPath 'Microsoft.NET.Sdk\Sdk\Sdk.props') -PathType Leaf)) {
            throw "The selected .NET SDK resolver path is missing: $env:MSBuildSDKsPath"
        }
        Write-Host "Using .NET SDK resolver path: $env:MSBuildSDKsPath" -ForegroundColor DarkGray
        Write-Host "Using .NET SDK MSBuild: $dotnet msbuild" -ForegroundColor DarkGray
        # Windows App SDK's inline GetLatestMSVCVersion task fails under this MSBuild host; pass the discovered toolchain directly.
        $msvcRoot = Join-Path $vs 'VC\Tools\MSVC'
        $msvcVersionDir = Get-ChildItem -LiteralPath $msvcRoot -Directory -ErrorAction SilentlyContinue |
            Sort-Object { [version]($_.Name -replace '^14\.', '14.') } -Descending |
            Select-Object -First 1
        if (-not $msvcVersionDir) { throw "Visual C++ compiler toolchain folder was not found: $msvcRoot" }
        # Forward slashes avoid trailing-backslash parsing problems in an MSBuild property value.
        $vcToolsInstallDir = ($msvcVersionDir.FullName -replace '\\', '/') + '/'
        $publishArgs += "/p:VCToolsInstallDir=$vcToolsInstallDir"
        Write-Host "Using Visual C++ toolchain: $vcToolsInstallDir" -ForegroundColor DarkGray
        & $dotnet msbuild @publishArgs *> $publishLog
        $publishExit = $LASTEXITCODE
    } finally { Pop-Location }
    if ($publishExit -ne 0) {
        $clientDir = Split-Path $clientProject -Parent
        $xamlObjDir = Join-Path $clientDir 'obj\x64\Release\net8.0-windows10.0.19041.0\win-x64'
        $xamlInput = Join-Path $xamlObjDir 'input.json'
        $xamlOutput = Join-Path $xamlObjDir 'output.json'
        # MSBuild's Exec wrapper only reports MSB3073; rerun the exact compiler command directly to capture its own diagnostics.
        $xamlCompilerExit = 'not-run'
        if (Test-Path $xamlInput -PathType Leaf) {
            $packageMatch = Select-String -Path $clientProject -Pattern '<WindowsAppSDKVersion>([^<]+)</WindowsAppSDKVersion>'
            $appSdkVersion = if ($packageMatch) { $packageMatch.Matches[0].Groups[1].Value } else { '1.8.260921001' }
            $nugetRoot = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { Join-Path $env:USERPROFILE '.nuget\packages' }
            $xamlCompiler = Join-Path $nugetRoot "microsoft.windowsappsdk\$appSdkVersion\tools\net472\XamlCompiler.exe"
            if (-not (Test-Path $xamlCompiler -PathType Leaf) -and (Test-Path $nugetRoot -PathType Container)) {
                $compilerCandidate = Get-ChildItem -LiteralPath $nugetRoot -Filter 'XamlCompiler.exe' -File -Recurse -ErrorAction SilentlyContinue |
                    Where-Object { $_.FullName -match '(?i)microsoft\.windowsappsdk' } | Select-Object -First 1
                if ($compilerCandidate) { $xamlCompiler = $compilerCandidate.FullName }
            }
            if (Test-Path $xamlCompiler -PathType Leaf) {
                Push-Location $clientDir
                try { & $xamlCompiler $xamlInput $xamlOutput *> $compilerLog; $xamlCompilerExit = $LASTEXITCODE }
                catch { $_ | Out-String | Set-Content $compilerLog -Encoding UTF8; $xamlCompilerExit = -1 }
                finally { Pop-Location }
            } else { "XamlCompiler.exe not found in NuGet global packages folder: $nugetRoot (expected version $appSdkVersion)" | Set-Content $compilerLog -Encoding UTF8 }
            Copy-Item $xamlInput $inputCopy -Force
            if (Test-Path $xamlOutput -PathType Leaf) { Copy-Item $xamlOutput $outputCopy -Force }
        } else { 'MSBuild did not leave obj/.../input.json; no direct XAML compiler rerun was possible.' | Set-Content $compilerLog -Encoding UTF8 }
        Limit-LogFile $publishLog 12582912
        Limit-LogFile $compilerLog 4194304
        Limit-LogFile $inputCopy 1048576
        Limit-LogFile $outputCopy 1048576
        $errorLines = @(Select-String -Path $publishLog -Pattern '(?i)(error\s+[A-Z]+\d+|XamlCompiler error|error\s*:)' |
            ForEach-Object { $_.Line.Trim() } | Select-Object -Unique)
        $diagnosticReport = Join-Path $logsDir 'winui-errors.txt'
        @(
            'Haven WinUI build failure summary'
            "Timestamp: $(Get-Date -Format o)"
            "Exit code: $publishExit"
            "Project: $clientProject"
            "MSBuild: $dotnet msbuild (SDK $selectedSdk)"
            "SDK: $selectedSdk ($sdkRoot)"
            "MSBuild runtime: .NET (required by SDK tasks)"
            "VC toolchain: $vcToolsInstallDir"
            "Capped MSBuild diagnostic log: $publishLog"
            "Direct XAML compiler output: $compilerLog (exit $xamlCompilerExit)"
            "XAML compiler input copy: $inputCopy"
            "XAML compiler output copy (if produced): $outputCopy"
            'Diagnostic bundle is capped below 25 MB; no binary log is generated.'
            ''
            'Compiler/build errors:'
            $errorLines
        ) | Set-Content -Path $diagnosticReport -Encoding UTF8
        Write-Host "WinUI publish failed. Focused error summary ($diagnosticReport):" -ForegroundColor Red
        if ($errorLines.Count -gt 0) { $errorLines | ForEach-Object { Write-Host $_ -ForegroundColor Red } }
        else { Write-Host 'No standard MSBuild error lines matched; see the direct XAML compiler output and captured input/output JSON.' -ForegroundColor Yellow }
        Write-Host "MSBuild log (capped): $publishLog" -ForegroundColor DarkGray
        Write-Host "Direct XAML compiler log: $compilerLog" -ForegroundColor DarkGray
        Write-Host "XAML input/output copies: $inputCopy ; $outputCopy" -ForegroundColor DarkGray
        throw "WinUI Client publish failed (exit $publishExit). Send the whole logs folder (under 25 MB) for diagnosis."
    }
    $clientExe = Join-Path $publishDir 'Haven.Client.exe'
    if (-not (Test-Path $clientExe -PathType Leaf)) { throw "WinUI executable was not produced: $clientExe" }

    Write-Host 'Creating a portable, directly runnable Haven folder...' -ForegroundColor Cyan
    $outputDir = Join-Path $project 'output'
    $portableDir = Join-Path $outputDir 'Haven-Portable'
    New-Item -ItemType Directory -Path $outputDir -Force | Out-Null
    Remove-Item $portableDir -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Path $portableDir -Force | Out-Null
    Copy-Item (Join-Path $publishDir '*') -Destination $portableDir -Recurse -Force
    Copy-Item $releaseHost -Destination (Join-Path $portableDir 'haven-host.exe') -Force
    Copy-Item (Join-Path $project 'Start-Haven.ps1') -Destination (Join-Path $portableDir 'Start-Haven.ps1') -Force
    Copy-Item (Join-Path $project 'ZAPUSTIT-HAVEN.bat') -Destination (Join-Path $portableDir 'ZAPUSTIT-HAVEN.bat') -Force
    Copy-Item (Join-Path $project 'assets\haven.ico') -Destination (Join-Path $portableDir 'Haven-Wings.ico') -Force
    try {
        $shortcutPath = Join-Path $portableDir 'Haven Control.lnk'
        $powershellExe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
        $shortcutArgs = '-NoLogo -NoProfile -ExecutionPolicy Bypass -NoExit -File "' + (Join-Path $portableDir 'Start-Haven.ps1') + '"'
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut($shortcutPath)
        $shortcut.TargetPath = $powershellExe
        $shortcut.Arguments = $shortcutArgs
        $shortcut.WorkingDirectory = $portableDir
        $shortcut.IconLocation = (Join-Path $portableDir 'Haven-Wings.ico')
        $shortcut.Save()
    } catch {
        Write-Warning ('Could not create the optional portable .lnk shortcut: ' + $_.Exception.Message)
    }
    @('# Haven Portable', '', 'Double-click `Haven Control.lnk` or `ZAPUSTIT-HAVEN.bat` to start Haven. A visible PowerShell diagnostic window stays open and prints launch errors.', '', 'Keep this entire folder together. Do not move only Haven.Client.exe.', '', 'Launcher log: `%LOCALAPPDATA%\Haven\logs\haven-launcher.log`', 'Client log: `%LOCALAPPDATA%\Haven\logs\haven-client.log`', 'Host log: `%LOCALAPPDATA%\Haven\logs\haven-host.log`') | Set-Content -Path (Join-Path $portableDir 'README.txt') -Encoding UTF8
    Write-Host "Portable app: $portableDir" -ForegroundColor Green

    Write-Host 'Creating the Haven installer...' -ForegroundColor Cyan
    & $iscc $installerScript
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed to create the installer.' }
    $setup = Join-Path $project 'output\Haven-Setup.exe'
    if (-not (Test-Path $setup -PathType Leaf)) { throw "Installer was not produced: $setup" }

    Write-Host 'Removing temporary build artifacts...' -ForegroundColor Yellow
    Push-Location (Join-Path $project 'host')
    try {
        & $cargo clean
        if ($LASTEXITCODE -ne 0) { Write-Warning 'Cargo cleanup was incomplete.' }
    } finally { Pop-Location }
    Remove-Item (Join-Path $project 'client\bin') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $project 'client\obj') -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "WinUI logs preserved in: $logsDir" -ForegroundColor DarkGray

    Write-Host ''
    Write-Host "DONE! Installer: $setup" -ForegroundColor Green
    Write-Host "Portable diagnostic launcher: $(Join-Path $portableDir 'ZAPUSTIT-HAVEN.bat')" -ForegroundColor Green
    try { Start-Process explorer.exe (Join-Path $project 'output') } catch { Write-Warning ('Could not open the output folder automatically: ' + $_.Exception.Message) }
} catch {
    $exitCode = 1
    Write-Host ''
    Write-Host ('BUILD FAILED: ' + $_.Exception.Message) -ForegroundColor Red
    if ($_.InvocationInfo.PositionMessage) { Write-Host $_.InvocationInfo.PositionMessage -ForegroundColor DarkGray }
    if ($_.ScriptStackTrace) { Write-Host ('PowerShell stack: ' + $_.ScriptStackTrace) -ForegroundColor DarkGray }
    Write-Host 'Build artifacts and logs were kept for troubleshooting.' -ForegroundColor Yellow
}

if ($exitCode -eq 0) {
    Write-Host 'Готово. Нажмите любую клавишу, чтобы закрыть.' -ForegroundColor Green
} else {
    Write-Host 'Сборка не завершена. Нажмите любую клавишу, чтобы закрыть.' -ForegroundColor Yellow
}
exit $exitCode
