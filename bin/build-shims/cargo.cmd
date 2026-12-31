@rem The runner is kit-build, beside this folder in a published copy; a checkout takes the published one. Without either Node runs the build.
@if defined CLAUDE_KIT_BUILD_PROGRAM goto node
@if exist "%~dp0..\kit-build.exe" goto own
@if not exist "%USERPROFILE%\.claude\claude-kit-runtime\current\bin\kit-build.exe" goto node
@"%USERPROFILE%\.claude\claude-kit-runtime\current\bin\kit-build.exe" --shim cargo %*
@exit /b %errorlevel%
:own
@"%~dp0..\kit-build.exe" --shim cargo %*
@exit /b %errorlevel%
:node
@node "%~dp0..\..\scripts\broker\build-run.mjs" cargo %*
