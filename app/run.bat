@echo off
setlocal
cd /d "%~dp0"
set "PYEXE=python"
where py >nul 2>&1 && set "PYEXE=py"
start "" http://127.0.0.1:8737/
%PYEXE% server.py
endlocal
