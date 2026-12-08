@echo off
setlocal
echo Manual cleanup for account-security build 20261107.
echo Remote: /opt/license-server-account-security-build-20261107 and three task files in /tmp.
echo Local: two task files in C:\Users\T14S\AppData\Local\Temp.
echo Source code, release delivery archive and Docker candidate image are preserved.
echo Automatic approval rejected cleanup. This script is for the user to run manually.
pause
scp "%~dp0cleanup-remote.py" root@60.205.127.117:/tmp/license-account-security-cleanup-20261107.py
if errorlevel 1 goto failed
ssh -o BatchMode=yes root@60.205.127.117 python3 /tmp/license-account-security-cleanup-20261107.py
if errorlevel 1 goto failed
if exist "C:\Users\T14S\AppData\Local\Temp\license-server-account-security-20261107.tar" del /q "C:\Users\T14S\AppData\Local\Temp\license-server-account-security-20261107.tar"
if exist "C:\Users\T14S\AppData\Local\Temp\license-account-buildx-20261107" del /q "C:\Users\T14S\AppData\Local\Temp\license-account-buildx-20261107"
echo Cleanup completed. Check any error messages above.
pause
exit /b 0
:failed
echo Cleanup failed. No retry or alternate deletion was attempted.
pause
exit /b 1
