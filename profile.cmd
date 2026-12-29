@echo off
rem Run this while the game is running. Optional: seconds to measure, for example  profile.cmd 60
cd /d "%~dp0"
if not exist reports md reports
for /f %%t in ('powershell -NoProfile -Command "Get-Date -Format yyyy-MM-dd_HH-mm-ss"') do set STAMP=%%t
"%~dp0mod-profiler.exe" %* "log=%~dp0..\native\logs" "out=%~dp0reports\%STAMP%.txt"
pause
