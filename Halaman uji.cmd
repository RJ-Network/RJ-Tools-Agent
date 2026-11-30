@echo off
rem Serves the local test page used by the "Uji lokal" module (127.0.0.1 only). Keep this window open.
cd /d "%~dp0"
echo Halaman uji lokal aktif di http://127.0.0.1:8791/app.html
echo Tutup jendela ini untuk mematikannya.
node tests\server.js 8791
pause
