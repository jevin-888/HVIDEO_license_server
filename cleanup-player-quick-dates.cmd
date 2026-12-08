@echo off
setlocal
rem Remove only this deployment's temporary files after checking the path.
set "TASK_CLEANUP=D:\HVIDEO\license-server\.deploy-player-quick-dates"
if not exist "%TASK_CLEANUP%\" exit /b 0
echo Temporary deployment folder: %TASK_CLEANUP%
choice /C YN /N /M "Delete this temporary folder? [Y/N] "
if errorlevel 2 exit /b 0
rmdir /S /Q "%TASK_CLEANUP%"
if exist "%TASK_CLEANUP%\" exit /b 1
echo Cleanup complete.
endlocal
