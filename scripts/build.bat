@echo off
rem Builds the release version. Installs nothing.
setlocal
call "%~dp0_common.bat" setup || goto :fail

cargo build --release --locked -p lf-app -p lf-cli || goto :fail
echo [ok] Built:
echo      %CD%\target\release\langfix.exe
echo      %CD%\target\release\lf-cli.exe
call "%~dp0_common.bat" pause "%~nx0"
exit /b 0

:fail
echo [error] The build failed. See the messages above.
echo         If link.exe is missing, install "Desktop development with C++" from the
echo         Visual Studio Build Tools.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 1
