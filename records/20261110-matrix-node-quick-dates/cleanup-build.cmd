@echo off
setlocal
del /f /q "%TEMP%\license-server-release-20261110-172528.tar"
del /f /q "%TEMP%\license-server-release-20261110-172948.tar"
del /f /q "%TEMP%\license-admin-live.html"
del /f /q "%TEMP%\license-admin-live-2.html"
echo Cleanup attempted. Review any remaining files manually.
endlocal
