@echo off
rem Shared by the other scripts: call "%~dp0_common.bat" <step>
goto %1

:setup
rem Works from any folder, and from a double click.
cd /d "%~dp0.."
where cargo >nul 2>nul
if not errorlevel 1 exit /b 0
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    exit /b 0
)
echo [error] Rust is not installed. Get it from https://rustup.rs, then run this again.
exit /b 1

:stop
rem Closes a running LangFix, so that its .exe can be replaced. %2 is a langfix.exe that knows --quit.
"%~2" --quit
if not errorlevel 1 exit /b 0
taskkill /f /im langfix.exe >nul 2>nul
rem Give Windows a moment to let go of the file.
ping -n 2 127.0.0.1 >nul
exit /b 0

:pause
rem Keeps the window open after a double click. Never waits in CI.
if defined CI exit /b 0
echo %cmdcmdline% | find /i "%~2" >nul
if not errorlevel 1 pause
exit /b 0
