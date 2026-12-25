@echo off
setlocal
cd /d "%~dp0"
set "PATH=%ProgramFiles%\nodejs;%PATH%;C:\msys64\ucrt64\bin"
set "XDG_DATA_DIRS=C:\msys64\ucrt64\share"
set "GSETTINGS_SCHEMA_DIR=C:\msys64\ucrt64\share\glib-2.0\schemas"
set "PYTHONUTF8=1"
if not exist ".venv\Scripts\python.exe" goto setup
if not exist "Volna.exe" goto setup
if not exist "C:\msys64\ucrt64\bin\libmpv-2.dll" goto setup
start "" "%~dp0Volna.exe"
exit /b
:setup
echo Run Setup.cmd first.
pause
