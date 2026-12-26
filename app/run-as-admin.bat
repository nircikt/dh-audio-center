@echo off
rem 写 EQ / 增益 / DRC 需要管理员（APO 参数在 HKLM 下）。此脚本会用 UAC 重新启动 run.bat。
powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath '%~dp0run.bat' -Verb RunAs"
