@echo off
setlocal
cd /d "%~dp0"
if not exist "target\release\reader-import.exe" goto build
if not exist ".tools\reader-evidence-target\release\reader-evidence.exe" goto build
if not exist "dist\pkg\iggy_reader_bg.wasm" goto build
goto run
:build
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Build-Desktop.ps1"
if errorlevel 1 exit /b 1
:run
node watch.mjs
