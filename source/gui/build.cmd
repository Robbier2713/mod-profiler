@echo off
rem Builds the window with the C# compiler that comes with Windows. Optional: where to put the program.
setlocal
cd /d "%~dp0"
set OUT=%~1
if "%OUT%"=="" set OUT=%~dp0..\..\Mod Profiler.exe
set NET=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319
"%NET%\csc.exe" /nologo /target:winexe /optimize+ /platform:x64 /codepage:65001 "/out:%OUT%" /resource:Window.xaml,Window.xaml /resource:Dark.xaml,Dark.xaml /resource:Vice.xaml,Vice.xaml /lib:"%NET%\WPF" /r:PresentationFramework.dll /r:PresentationCore.dll /r:WindowsBase.dll /r:System.Xaml.dll Gui.cs
