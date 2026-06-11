@echo off
setlocal EnableExtensions
title Dogsled

REM Always run from the repo root (where this batch file lives)
cd /d "%~dp0"

REM --- Python + Code Puppy: PATH for child tools + explicit env for Dogsled PTY spawn ---
if exist "C:\Python313\python.exe" (
    set "PATH=C:\Python313;C:\Python313\Scripts;%PATH%"
    set "DOGSLED_PYTHON=C:\Python313\python.exe"
)
if exist "%APPDATA%\Python\Python313\Scripts\code-puppy.exe" (
    set "PATH=%APPDATA%\Python\Python313\Scripts;%PATH%"
    set "DOGSLED_CODE_PUPPY=%APPDATA%\Python\Python313\Scripts\code-puppy.exe"
)
if exist "%APPDATA%\Python\Python312\Scripts\code-puppy.exe" (
    set "PATH=%APPDATA%\Python\Python312\Scripts;%PATH%"
    if not defined DOGSLED_CODE_PUPPY set "DOGSLED_CODE_PUPPY=%APPDATA%\Python\Python312\Scripts\code-puppy.exe"
)
if exist "%LOCALAPPDATA%\Programs\Python\Python313\python.exe" (
    set "PATH=%LOCALAPPDATA%\Programs\Python\Python313;%LOCALAPPDATA%\Programs\Python\Python313\Scripts;%PATH%"
    if not defined DOGSLED_PYTHON set "DOGSLED_PYTHON=%LOCALAPPDATA%\Programs\Python\Python313\python.exe"
)

REM --- Tooling checks ---
where node >nul 2>&1 || (
    echo [ERROR] Node.js not found on PATH. Install Node 22+ and reopen.
    pause
    exit /b 1
)
where npm >nul 2>&1 || (
    echo [ERROR] npm not found on PATH.
    pause
    exit /b 1
)
where cargo >nul 2>&1 || (
    echo [ERROR] Rust/cargo not found on PATH. Install from https://rustup.rs
    pause
    exit /b 1
)

if defined DOGSLED_CODE_PUPPY (
    echo Code Puppy: %DOGSLED_CODE_PUPPY%
) else if defined DOGSLED_PYTHON (
    "%DOGSLED_PYTHON%" -m code_puppy --version >nul 2>&1 || (
        echo [ERROR] code-puppy module not found for %DOGSLED_PYTHON%
        echo         Install with: uv tool install code-puppy==0.0.550  (or run via: uvx code-puppy -i)
        pause
        exit /b 1
    )
    echo Code Puppy: %DOGSLED_PYTHON% -m code_puppy
) else (
    where code-puppy >nul 2>&1 || python -m code_puppy --version >nul 2>&1 || (
        echo [ERROR] code-puppy not found.
        echo         Install with: uv tool install code-puppy==0.0.550  (or run via: uvx code-puppy -i)
        pause
        exit /b 1
    )
)

if not exist "node_modules\" (
    echo Installing npm dependencies...
    call npm install
    if errorlevel 1 (
        echo [ERROR] npm install failed.
        pause
        exit /b 1
    )
)

echo.
echo Starting Dogsled (Tauri dev)...
echo Project: %CD%
echo.

call npm run tauri:dev
set "EXITCODE=%ERRORLEVEL%"
if not "%EXITCODE%"=="0" (
    echo.
    echo Dogsled exited with code %EXITCODE%.
    pause
)
exit /b %EXITCODE%
