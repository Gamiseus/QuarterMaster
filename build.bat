@echo off
rem Builds QuarterMaster into dist\. Set the version in Cargo.toml, then run this. That is all.
rem
rem   build            a release: installer, portable zip and language packs, in dist\
rem   build programs   only the programs, in target\release\
rem   build dev        starts the launcher from source, for working on its pages
rem   build test       runs the tests
rem   build site       the program that builds the website
rem   build clean      deletes everything the commands above made
rem
rem The script is tools\build.ps1.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\build.ps1" %*
