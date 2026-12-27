@echo off
setlocal
cd /d "%~dp0"
rem Tests Porchlight without starting it. The whole report is in target\tests.txt.
if not exist target mkdir target
echo Testing. The first time takes a few minutes.
cargo test --release -p porchlight -p porchlight-core -- --nocapture >target\tests.txt 2>&1
if errorlevel 1 goto failed
findstr /b /c:"proof:" target\tests.txt
findstr /b /c:"test result:" target\tests.txt
echo.
echo All tests passed.
pause
exit /b 0

:failed
echo.
findstr /c:"FAILED" /c:"panicked" target\tests.txt
findstr /b /c:"error" target\tests.txt
echo.
echo Something failed. All of it is in target\tests.txt.
pause
exit /b 1
