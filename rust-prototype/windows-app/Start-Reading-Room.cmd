@echo off
setlocal
set "READER_DESKTOP_ROOT=%~dp0.."
set "EXE=%~dp0..\.tools\w\release\reading-room-windows.exe"
if not exist "%EXE%" set "EXE=%~dp0..\.tools\w\debug\reading-room-windows.exe"
if not exist "%EXE%" (
  echo The Windows development shell is not built yet. Run Build-Windows-Msvc.ps1 first.
  pause
  exit /b 1
)
start "" "%EXE%"
endlocal