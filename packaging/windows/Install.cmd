@echo off
rem Double-click to install or update for the current user.
if not exist "%~dp0install.ps1" goto alone
if not exist "%~dp0skylight.exe" if not exist "%~dp0..\..\target\release\skylight.exe" goto alone
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"
if errorlevel 1 pause
exit /b
:alone
echo Please unpack the whole zip first, then open Install in the unpacked folder.
pause
exit /b 1
