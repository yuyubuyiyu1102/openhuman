# OpenHuman/OfficeAI 开发环境一键启动
# 用法: powershell -File dev.ps1 或直接在 PowerShell 里 .\dev.ps1

$env:INCLUDE = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\include;C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\ATLMFC\include;C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\VS\include;C:\Program Files (x86)\Windows Kits\10\include\10.0.26100.0\ucrt;C:\Program Files (x86)\Windows Kits\10\include\10.0.26100.0\um;C:\Program Files (x86)\Windows Kits\10\include\10.0.26100.0\shared;C:\Program Files (x86)\Windows Kits\10\include\10.0.26100.0\winrt;C:\Program Files (x86)\Windows Kits\10\include\10.0.26100.0\cppwinrt"

$env:LIB = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\lib\x64;C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\ATLMFC\lib\x64;C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\VS\lib\x64;C:\Program Files (x86)\Windows Kits\10\lib\10.0.26100.0\ucrt\x64;C:\Program Files (x86)\Windows Kits\10\lib\10.0.26100.0\um\x64"

$env:_CL_ = "/utf-8 /wd4819"

# File-based keyring for dev (avoids Windows Credential Manager)
$env:OPENHUMAN_KEYRING_BACKEND = "file"

# CEF DLLs needed at runtime
$env:PATH = "C:\Users\Administrator\AppData\Local\tauri-cef\146.0.9\cef_windows_x86_64;$env:PATH"
$env:PATH = "e:\openhuman\app;$env:PATH"

& e:\openhuman\.cache\cargo-install\bin\cargo-tauri.exe dev
