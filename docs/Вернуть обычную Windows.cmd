@echo off
chcp 65001 >nul
"%~dp0Orbit.exe" --restore
start "" "%WINDIR%\explorer.exe"
echo Обычный запуск Windows возвращён. Перезайдите в систему.
pause
