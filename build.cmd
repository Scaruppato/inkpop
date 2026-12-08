@echo off
rem Builds InkPop.exe with Rust (cargo) and starts it. Needs Rust + Visual Studio Build Tools.
cd /d "%~dp0"
taskkill /im InkPop.exe /f >nul 2>&1
ping -n 2 127.0.0.1 >nul
cargo build --release || exit /b 1
copy /y target\release\InkPop.exe InkPop.exe >nul || exit /b 1
start "" "%~dp0InkPop.exe"
echo InkPop built and started.
