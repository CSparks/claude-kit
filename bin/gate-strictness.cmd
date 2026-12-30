@echo off
rem Runs the published kit runtime's program, or its copy of the script when it holds none (KIT-T2574); CLAUDE_KIT_LIVE=1 runs this checkout's script (KIT-T1633).
setlocal
set "kit_script=scripts\gate-strictness.mjs"
set "kit_target=%~dp0..\%kit_script%"
set "kit_home=%CLAUDE_HOME%"
if not defined kit_home set "kit_home=%USERPROFILE%\.claude"
set "kit_runtime=%CLAUDE_KIT_RUNTIME%"
if not defined kit_runtime set "kit_runtime=%kit_home%\claude-kit-runtime"
if not "%CLAUDE_KIT_LIVE%"=="1" if exist "%kit_runtime%\current\%kit_script%" set "kit_target=%kit_runtime%\current\%kit_script%"
set "kit_run=node "%kit_target%""
if not "%CLAUDE_KIT_LIVE%"=="1" if exist "%kit_runtime%\current\rust\crates\kit-records" if exist "%kit_runtime%\current\bin\kit.exe" set "kit_run="%kit_runtime%\current\bin\kit.exe" gate-strictness"
%kit_run% %*
