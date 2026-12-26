@echo off
cd /d "%~dp0"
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
