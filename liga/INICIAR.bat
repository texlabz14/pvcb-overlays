@echo off
chcp 65001 >nul
cd /d "%~dp0"
where node >nul 2>nul
if errorlevel 1 (
  echo Falta instalar o Node.js. Vai a https://nodejs.org, instala a versao LTS e abre este ficheiro outra vez.
  pause
  exit /b 1
)
if not exist node_modules (
  echo A preparar tudo pela primeira vez...
  call npm install --omit=dev
  if errorlevel 1 (
    pause
    exit /b 1
  )
)
node servidor.mjs
pause
