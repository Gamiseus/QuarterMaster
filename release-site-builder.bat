@echo off
rem Releases the site builder: checks, then tags this commit qm-site-builder-v<version> and pushes
rem the tag. GitHub builds qm-site-builder.exe and publishes it as a pre-release; the script waits
rem for it and offers to pin it in the site repository. The version is the one in
rem tools\qm-site-builder\Cargo.toml. Pass -DryRun to run the checks only.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\release-site-builder.ps1" %*
set RESULT=%ERRORLEVEL%
pause
exit /b %RESULT%
