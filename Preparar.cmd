@echo off
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "%~dp0Preparar.ps1"
if errorlevel 1 echo A preparacao falhou. Confira a mensagem acima e tente novamente.
pause
