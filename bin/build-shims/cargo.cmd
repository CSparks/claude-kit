@rem A published copy holds the build runner, which starts Node only for a build it does not carry out itself (KIT-T2574).
@if defined CLAUDE_KIT_BUILD_PROGRAM goto node
@if not exist "%~dp0..\kit-build.exe" goto node
@"%~dp0..\kit-build.exe" --shim cargo %*
@exit /b %errorlevel%
:node
@node "%~dp0..\..\scripts\broker\build-run.mjs" cargo %*
