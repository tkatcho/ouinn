@echo off
setlocal
cd /d "%~dp0"
rem run.bat builds, tests and starts Porchlight. "run.bat fast" leaves the tests out.
rem A copy that is still running by the clock would be in the way of the new one.
if exist target\release\porchlight.exe if exist "%LOCALAPPDATA%\Porchlight\porchlight.db" (
  target\release\porchlight.exe --quit
  ping -n 2 127.0.0.1 >nul
)
set KIND=
cargo build --release
if errorlevel 1 (
  echo.
  echo The voice network did not build here. Trying again without it, noise removal will be lighter.
  set KIND=--no-default-features
  cargo build --release --no-default-features
)
if errorlevel 1 (
  pause
  exit /b 1
)
if /i "%~1"=="fast" goto start

rem Only a build that is new needs testing.
if exist target\tested.exe fc /b target\release\porchlight.exe target\tested.exe >nul 2>nul && goto start
echo.
echo Testing this build. The first time takes a few minutes, "run.bat fast" skips it.
cargo test --release -p porchlight -p porchlight-core %KIND% -- --nocapture >target\tests.txt 2>&1
if errorlevel 1 goto failed
findstr /b /c:"proof:" target\tests.txt
findstr /b /c:"test result:" target\tests.txt
copy /y target\release\porchlight.exe target\tested.exe >nul
echo All tests passed.
goto start

:failed
echo.
findstr /c:"FAILED" /c:"panicked" target\tests.txt
findstr /b /c:"error" target\tests.txt
echo.
echo Something is broken in this build. All of it is in target\tests.txt.
choice /m "Start it anyway"
if errorlevel 2 exit /b 1

:start
target\release\porchlight.exe
if errorlevel 1 pause
