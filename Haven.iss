#define AppName "Haven Minecraft Control"
#define AppVersion "0.3.40"
[Setup]
AppId={{B3E1E11D-85DC-4D83-9B93-6E4B1A7E0901}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Haven
DefaultDirName={autopf}\Haven Minecraft Control
DefaultGroupName=Haven Minecraft Control
UsePreviousAppDir=yes
Uninstallable=yes
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\Haven-Wings.ico
CloseApplications=no
RestartApplications=no
OutputDir=..\output
OutputBaseFilename=Haven-Setup
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible
PrivilegesRequired=admin
WizardStyle=modern
SetupIconFile=..\web\haven.ico
DisableProgramGroupPage=yes
Compression=lzma2
SolidCompression=yes
SetupLogging=yes
MinVersion=10.0.19041
[Dirs]
Name: "{localappdata}\Haven\logs"; Permissions: users-modify
[InstallDelete]
; Remove only obsolete files left by the retired WebView/Wry client. The current client does not use WebView.
Type: filesandordirs; Name: "{app}\mc-control.exe.WebView2"
Type: files; Name: "{app}\mc-control.exe"
[Files]
Source: "..\target\release\haven-host.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\client\Haven.Client\bin\x64\Release\net8.0-windows10.0.19041.0\win-x64\publish\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\web\haven.ico"; DestDir: "{app}"; DestName: "Haven-Wings.ico"; Flags: ignoreversion
Source: "..\Start-Haven.ps1"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{group}\Haven Control"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoLogo -NoProfile -ExecutionPolicy Bypass -NoExit -File ""{app}\Start-Haven.ps1"""; WorkingDir: "{app}"; IconFilename: "{app}\Haven-Wings.ico"
Name: "{group}\Папка Haven"; Filename: "{sys}\explorer.exe"; Parameters: "{app}"
Name: "{group}\Удалить Haven"; Filename: "{uninstallexe}"
Name: "{group}\Логи Haven"; Filename: "{sys}\explorer.exe"; Parameters: "{localappdata}\Haven\logs"
Name: "{autodesktop}\Haven Control"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoLogo -NoProfile -ExecutionPolicy Bypass -NoExit -File ""{app}\Start-Haven.ps1"""; WorkingDir: "{app}"; IconFilename: "{app}\Haven-Wings.ico"; Tasks: desktopicon
[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"
[Run]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoLogo -NoProfile -ExecutionPolicy Bypass -NoExit -File ""{app}\Start-Haven.ps1"""; WorkingDir: "{app}"; Description: "Запустить Haven Control"; Flags: postinstall skipifsilent nowait

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  ScriptPath, ScriptText: String;
begin
  Result := '';
  ScriptPath := ExpandConstant('{tmp}\haven-prepare-install.ps1');
  ScriptText :=
    '$app = @(Get-Process -Name Haven.Client -ErrorAction SilentlyContinue)' + #13#10 +
    '$hostProc = @(Get-Process -Name haven-host -ErrorAction SilentlyContinue)' + #13#10 +
    '$legacy = @(Get-Process -Name mc-control -ErrorAction SilentlyContinue)' + #13#10 +
    'if ($legacy.Count -gt 0) {' + #13#10 +
    '  try { Invoke-RestMethod -Uri "http://127.0.0.1:4173/api/stop" -Method Post -TimeoutSec 28 | Out-Null } catch { exit 10 }' + #13#10 +
    '  try { Invoke-RestMethod -Uri "http://127.0.0.1:4173/api/app/quit" -Method Post -TimeoutSec 5 | Out-Null } catch { foreach ($x in $legacy) { Stop-Process -Id $x.Id -Force -ErrorAction SilentlyContinue } }' + #13#10 +
    '}' + #13#10 +
    'if ($hostProc.Count -gt 0) {' + #13#10 +
    '  $serverRunning = $false' + #13#10 +
    '  try { $hostState = Invoke-RestMethod -Uri "http://127.0.0.1:4174/api/app/installer-status" -Method Get -TimeoutSec 3; $serverRunning = [bool]$hostState.server_running } catch {' + #13#10 +
    '    try { $hostIds = @($hostProc | ForEach-Object { $_.Id }); $javaChildren = @(Get-CimInstance Win32_Process -ErrorAction Stop | Where-Object { $_.Name -in @("java.exe", "javaw.exe") -and $hostIds -contains [int]$_.ParentProcessId }); $serverRunning = $javaChildren.Count -gt 0 } catch { exit 12 }' + #13#10 +
    '  }' + #13#10 +
    '  if ($serverRunning) {' + #13#10 +
    '    try { Invoke-RestMethod -Uri "http://127.0.0.1:4174/api/stop" -Method Post -TimeoutSec 28 | Out-Null } catch { exit 10 }' + #13#10 +
    '  }' + #13#10 +
    '  try { Invoke-RestMethod -Uri "http://127.0.0.1:4174/api/app/quit" -Method Post -TimeoutSec 5 | Out-Null } catch { foreach ($x in $hostProc) { Stop-Process -Id $x.Id -Force -ErrorAction SilentlyContinue } }' + #13#10 +
    '}' + #13#10 +
    'foreach ($x in $app) { Stop-Process -Id $x.Id -Force -ErrorAction SilentlyContinue }' + #13#10 +
    '$deadline = (Get-Date).AddSeconds(5)' + #13#10 +
    'do {' + #13#10 +
    '  Start-Sleep -Milliseconds 250' + #13#10 +
    '  $left = @(Get-Process -Name Haven.Client -ErrorAction SilentlyContinue; Get-Process -Name haven-host -ErrorAction SilentlyContinue)' + #13#10 +
    '} while ($left.Count -gt 0 -and (Get-Date) -lt $deadline)' + #13#10 +
    'if ($left.Count -gt 0) {' + #13#10 +
    '  foreach ($x in $left) { Stop-Process -Id $x.Id -Force -ErrorAction SilentlyContinue }' + #13#10 +
    '  Start-Sleep -Seconds 2' + #13#10 +
    '  $left = @(Get-Process -Name Haven.Client -ErrorAction SilentlyContinue; Get-Process -Name haven-host -ErrorAction SilentlyContinue)' + #13#10 +
    '}' + #13#10 +
    'if ($left.Count -gt 0) { exit 11 }';
  if not SaveStringToFile(ScriptPath, ScriptText, False) then
  begin
    Result := 'Не удалось подготовить безопасное завершение Haven. Закрой Haven Client и повтори установку.';
    exit;
  end;
  if not Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + ScriptPath + '"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    Result := 'Не удалось запустить PowerShell для штатного завершения Haven. Закрой Haven Client и повтори установку.';
    exit;
  end;
  if ResultCode = 10 then
    Result := 'Сервер Minecraft работает, но Haven не смог безопасно остановить его. Останови сервер вручную и повтори установку.'
  else if ResultCode = 12 then
    Result := 'Не удалось проверить, работает ли сервер. Закрой старый Haven Host и повтори установку.'
  else if ResultCode <> 0 then
    Result := 'Процесс Haven не закрылся. Закрой Haven Client и повтори установку.';
end;
