@echo off
REM Copy project excluding node_modules and dist folders

set SOURCE=c:\Users\nardo\Music\gym-desktop-app\gym-desktop-app
set DEST=c:\Users\nardo\Music\new-gym-app

echo Creating destination directory...
mkdir "%DEST%" 2>nul

echo Copying files (excluding node_modules, dist, and target)...
robocopy "%SOURCE%" "%DEST%" /E /XD node_modules dist target .git /XF package-lock.json

echo.
echo Copy complete!
echo.
echo Next steps:
echo 1. cd %DEST%
echo 2. npm install
echo 3. git init
echo 4. git add .
echo 5. git commit -m "Initial commit"
echo.
pause
