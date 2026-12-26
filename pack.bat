@echo off
setlocal
cd /d "%~dp0"
rem Makes a zip to send to friends: share\Porchlight-<version>.zip
rem It is built on its own, with everything Windows needs inside, so that it also starts on a computer without developer tools.
for /f "tokens=2 delims==" %%v in ('findstr /b /c:"version" Cargo.toml') do if not defined VER set VER=%%v
set VER=%VER: =%
set VER=%VER:"=%
set RUSTFLAGS=-C target-feature=+crt-static
set CARGO_TARGET_DIR=target\share
set KIND=
cargo build --release
if errorlevel 1 (
  set KIND=--no-default-features
  cargo build --release --no-default-features
)
if errorlevel 1 goto failed
echo.
echo Testing it. Nothing is packed if a test fails.
cargo test --release -p porchlight -p porchlight-core %KIND% -- --nocapture >target\tests-share.txt 2>&1
if errorlevel 1 (
  findstr /c:"FAILED" /c:"panicked" target\tests-share.txt
findstr /b /c:"error" target\tests-share.txt
  goto failed
)
if exist share\Porchlight rmdir /s /q share\Porchlight
mkdir share\Porchlight
copy /y target\share\release\porchlight.exe share\Porchlight\Porchlight.exe >nul
copy /y "assets\READ ME FIRST.txt" share\Porchlight\ >nul
powershell -NoProfile -Command "Compress-Archive -Force -Path 'share\Porchlight' -DestinationPath 'share\Porchlight-%VER%.zip'"
if errorlevel 1 goto failed
echo.
echo Done: share\Porchlight-%VER%.zip
echo Send that file to your friends. They need the same version as you.
explorer share
pause
exit /b 0

:failed
echo.
echo It was not packed.
pause
exit /b 1
