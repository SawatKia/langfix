@echo off
rem Runs the tests.
rem   test.bat         everything that is safe to run while you work
rem   test.bat full    also the tests that take over the keyboard and clipboard for half a minute
setlocal
call "%~dp0_common.bat" setup || goto :fail

echo [1/3] Formatting
cargo fmt --all --check || goto :fail
echo [2/3] Lints
cargo clippy --workspace --all-targets --locked -- -D warnings || goto :fail
echo [3/3] Tests
cargo test --workspace --locked || goto :fail

if /i not "%~1"=="full" goto :ok
echo [full] Don't touch the keyboard or mouse until this is done.
cargo build -p lf-app --locked || goto :fail
call "%~dp0_common.bat" stop "target\debug\langfix.exe"
cargo test -p lf-app --locked -- --ignored || goto :fail

:ok
echo [ok] All tests passed.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 0

:fail
echo [error] Something failed. See the messages above.
call "%~dp0_common.bat" pause "%~nx0"
exit /b 1
