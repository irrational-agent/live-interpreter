@echo off
rem Asks for both API keys. Double-click it before the first start.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\set-key.ps1" -Name ELEVENLABS_API_KEY
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\set-key.ps1" -Name ANTHROPIC_API_KEY
echo.
pause
