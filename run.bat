@echo off
setlocal
cd /d "%~dp0"
rem Builds and starts Porchlight. test.bat runs the tests.
rem A copy that is still running by the clock would be in the way of the new one.
if exist target\release\porchlight.exe if exist "%LOCALAPPDATA%\Porchlight\porchlight.db" (
  target\release\porchlight.exe --quit
  ping -n 2 127.0.0.1 >nul
)
cargo build --release
if errorlevel 1 (
  echo.
  echo The voice network did not build here. Trying again without it, noise removal will be lighter.
  cargo build --release --no-default-features
)
if errorlevel 1 (
  pause
  exit /b 1
)
target\release\porchlight.exe
if errorlevel 1 pause
