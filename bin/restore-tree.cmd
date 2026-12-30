@echo off
rem Runs the published kit runtime's program (KIT-T2574); CLAUDE_KIT_LIVE=1 runs the one built in this checkout (KIT-T1633).
setlocal
set "kit_home=%CLAUDE_HOME%"
if not defined kit_home set "kit_home=%USERPROFILE%\.claude"
set "kit_runtime=%CLAUDE_KIT_RUNTIME%"
if not defined kit_runtime set "kit_runtime=%kit_home%\claude-kit-runtime"
set "kit_program=%kit_runtime%\current\bin\kit.exe"
if "%CLAUDE_KIT_LIVE%"=="1" set "kit_program=%~dp0..\rust\target\debug\kit.exe"
if not exist "%kit_program%" echo restore-tree: no kit program at "%kit_program%": publish the kit (npm run publish:runtime), or for CLAUDE_KIT_LIVE=1 run cargo build -p kit-api in rust/>&2& exit /b 1
"%kit_program%" restore-tree %*
