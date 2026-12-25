@echo off
setlocal
cd /d "%~dp0"
set "PYTHONUTF8=1"
set "MSYS2=C:\msys64"
if not exist "%MSYS2%\usr\bin\bash.exe" (
  winget install -e --id MSYS2.MSYS2 --location "%MSYS2%" || goto fail
)
if not exist "%MSYS2%\usr\bin\bash.exe" goto fail
set "MSYSTEM=UCRT64"
"%MSYS2%\usr\bin\bash.exe" -lc "test -f /var/lib/pacman/sync/ucrt64.db || pacman -Sy || exit 1; pacman -S --needed --noconfirm mingw-w64-ucrt-x86_64-gtk4 mingw-w64-ucrt-x86_64-mpv mingw-w64-ucrt-x86_64-adwaita-icon-theme" || goto fail
if not exist "Volna.exe" (
  "%MSYS2%\usr\bin\bash.exe" -lc "test -f /var/lib/pacman/sync/ucrt64.db || pacman -Sy || exit 1; pacman -S --needed --noconfirm mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-rust mingw-w64-ucrt-x86_64-pkgconf" || goto fail
  setlocal
  set "PATH=%MSYS2%\ucrt64\bin;%MSYS2%\usr\bin;%PATH%"
  "%MSYS2%\ucrt64\bin\cargo.exe" build --release --locked || goto fail
  copy /y target\release\volna.exe Volna.exe || goto fail
  endlocal
)
py -3.12 -V >nul 2>&1
if errorlevel 1 (
  if not exist "%LocalAppData%\Programs\Python\Python312\python.exe" (
    winget install -e --id Python.Python.3.12 --scope user || goto fail
  )
)
if exist "%LocalAppData%\Programs\Python\Python312\python.exe" (
  "%LocalAppData%\Programs\Python\Python312\python.exe" -m venv .venv || goto fail
) else (
  py -3.12 -m venv .venv || goto fail
)
.venv\Scripts\python.exe -m pip install -r requirements.txt || goto fail
.venv\Scripts\python.exe -c "import win32cred, yandex_music, sounddevice, vosk" || goto fail
set "PATH=%ProgramFiles%\nodejs;%PATH%"
where npm.cmd >nul 2>&1
if errorlevel 1 (
  winget install -e --id OpenJS.NodeJS.LTS || goto fail
)
call npm.cmd ci || goto fail
call node_modules\.bin\playwright-core.cmd install chromium || goto fail
if not exist "vosk-model-small-ru-0.22\am\final.mdl" (
  choice /m "Download the optional Russian voice model and enable microphone commands"
  if not errorlevel 2 (
    curl.exe -fL https://alphacephei.com/vosk/models/vosk-model-small-ru-0.22.zip -o voice-model.zip || goto fail
    tar.exe -xf voice-model.zip || goto fail
    del voice-model.zip
  )
)
echo Installation complete. Open Start.cmd to play.
pause
exit /b 0
:fail
echo Setup failed. Check the message above and run Setup.cmd again.
pause
exit /b 1
