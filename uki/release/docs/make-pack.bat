@echo off
rem Build kkl.ukpack, the art pack UKi draws with.
rem   make-pack.bat                    downloads Kisekae Local 108.1 from the SPNATI repository (44 MB) and builds it
rem   make-pack.bat "C:\path\to\kkl"   builds it from your own KKL 108.1 (the folder holding kkl.exe)
setlocal
set "HERE=%~dp0"
set "KKL=%~1"
if not "%KKL%"=="" goto build

set "KKL=%HERE%kkl-108.1\dist108.1"
if exist "%KKL%\k_kisekae2_swf" goto build
echo Downloading Kisekae Local 108.1 from gitgud.io/spnati ...
"%SystemRoot%\System32\curl.exe" -L --fail -o "%HERE%kkl-108.1.zip" "https://gitgud.io/spnati/spnati/-/raw/master/tools/kkl/kkl-108.1.zip"
if errorlevel 1 (
  echo Download failed. Download kkl-108.1.zip yourself from
  echo   https://gitgud.io/spnati/spnati/-/blob/master/tools/kkl/kkl-108.1.zip
  echo unpack it and run: make-pack.bat "the unpacked dist108.1 folder"
  exit /b 1
)
mkdir "%HERE%kkl-108.1" 2>nul
"%SystemRoot%\System32\tar.exe" -xf "%HERE%kkl-108.1.zip" -C "%HERE%kkl-108.1"
if errorlevel 1 (
  echo Could not unpack kkl-108.1.zip.
  exit /b 1
)
del "%HERE%kkl-108.1.zip"

:build
echo Building kkl.ukpack from "%KKL%" ...
"%HERE%uki-convert.exe" "%KKL%" "%HERE%data\recipe.json" "%HERE%kkl.ukpack"
if errorlevel 1 (
  echo Building the pack failed.
  exit /b 1
)
echo.
echo Done: %HERE%kkl.ukpack
echo Copy it into your game (UKi README, "Use the pack in your game") or a Mall Day demo (its README.txt says where).
