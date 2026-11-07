@echo off
rem Run a command with the MSVC environment loaded, and nothing else.
rem
rem Experiment 003's toolchain notes, as a script rather than as prose someone
rem has to remember: the Swift Windows toolchain needs the MSVC environment for
rem its clang headers, and without it swiftc fails building _Builtin_intrinsics.
rem On this machine the Visual Studio Community install has an incomplete
rem VC\Auxiliary\Build - vcvars64.bat is there but the vcvarsall.bat it calls is
rem not - so it is the BuildTools install that works.
rem
rem Override with VCVARS to point somewhere else.
if "%VCVARS%"=="" set "VCVARS=C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
if not exist "%VCVARS%" (
  echo with-msvc: no vcvars at "%VCVARS%" - set VCVARS to a complete VC\Auxiliary\Build 1>&2
  exit /b 2
)
call "%VCVARS%" >nul 2>&1
%*
