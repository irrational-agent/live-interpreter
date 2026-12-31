@echo off
rem Puts a shortcut to the window on the desktop, in the archive or after `cargo build --release`.
set "PROGRAM=%~dp0live-interpreter.exe"
if not exist "%PROGRAM%" set "PROGRAM=%~dp0target\release\live-interpreter.exe"
"%PROGRAM%" shortcut %*
echo.
pause
