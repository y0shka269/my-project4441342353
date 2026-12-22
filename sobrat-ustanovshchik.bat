@echo off
setlocal
chcp 65001 >nul
cd /d "%~dp0"
echo Starting Haven build...
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0sobrat-ustanovshchik.ps1"
set "BUILD_EXIT=%ERRORLEVEL%"
if "%BUILD_EXIT%"=="0" (
  echo Build script completed successfully.
) else (
  echo BUILD FAILED with exit code %BUILD_EXIT%.
  echo Press any key to close this window.
)
pause >nul
exit /b %BUILD_EXIT%
