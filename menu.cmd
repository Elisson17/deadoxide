@echo off
setlocal
cd /d "%~dp0"
if not "%~1"=="" set "PZ_ROOT=%~1"
if not defined PZ_ROOT (
  echo Set PZ_ROOT or pass the folder containing projectzomboid.jar.
  exit /b 2
)
cargo run --locked -p zomboid-client -- "%PZ_ROOT%" --menu
exit /b %errorlevel%
