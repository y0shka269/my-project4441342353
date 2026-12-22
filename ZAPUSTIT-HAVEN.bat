@echo off
setlocal
chcp 65001 >nul
cd /d "%~dp0"
echo Starting Haven diagnostic launcher...
if not exist "%~dp0Start-Haven.ps1" (
  echo ERROR: Start-Haven.ps1 was not found in:
  echo %~dp0
  echo Keep the complete Haven-Portable folder together.
  pause
  exit /b 2
)
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -ExecutionPolicy Bypass -NoExit -File "%~dp0Start-Haven.ps1"
