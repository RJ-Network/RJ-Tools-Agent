@echo off
rem One click: build what changed (a few seconds when nothing did), then start RJ Tools.
cd /d "%~dp0"
echo Menyiapkan RJ Tools... build pertama bisa beberapa menit.
cargo build --release -p rj-tools -p rj-mcp --locked
if errorlevel 1 (
  echo.
  echo Build gagal. Bila RJ Tools sedang terbuka, tutup dulu lalu coba lagi.
  pause
  exit /b 1
)
start "" "target\release\rj-tools.exe"
