# Packages target\release\jai.exe as JAI.exe in the project folder (next to models\ and
# runtime\), together with the DLLs it loads, so the app does not depend on anything installed
# system-wide. Called by build.bat.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$src = Join-Path $root 'target\release\jai.exe'
$dst = Join-Path $root 'JAI.exe'

if (Get-Process -Name 'JAI' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $dst }) {
    throw 'J.A.I. is running. Quit it first ("JAI, shut down", or tray icon > Quit).'
}

# 1. The executable. It is built for the Windows GUI subsystem (windows_subsystem in main.rs),
#    so no console window ever opens; checked here so a regression cannot slip through.
$bytes = [IO.File]::ReadAllBytes($src)
$pe = [BitConverter]::ToInt32($bytes, 0x3C)
if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x00004550) { throw "$src is not a PE executable" }
$subsystem = [BitConverter]::ToUInt16($bytes, $pe + 4 + 20 + 68)   # "PE\0\0" + COFF header + Subsystem offset
if ($subsystem -ne 2) { throw "$src is a console program (subsystem $subsystem); it would open a terminal window" }
Copy-Item $src $dst -Force
Write-Host "JAI.exe           $([math]::Round($bytes.Length / 1MB, 1)) MB (native window, no console)"

# 2. DirectML (ONNX Runtime GPU provider) and the Visual C++ runtime, deployed app-locally.
Copy-Item (Join-Path $root 'target\release\DirectML.dll') $root -Force
$crt = Get-ChildItem "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1
if ($crt) {
    foreach ($dll in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item (Join-Path $crt.FullName $dll) $root -Force
    }
    Write-Host "runtime DLLs      DirectML + Visual C++ ($($crt.Parent.Parent.Name))"
} else {
    Write-Warning 'Visual C++ redistributable files not found; JAI.exe will use the system-wide runtime.'
}
# The Vulkan loader that Whisper's graphics-card path links to (from the GPU driver or the Vulkan
# SDK): on a PC without one JAI.exe would not start; without a card it hears on the CPU.
Copy-Item (Join-Path $env:SystemRoot 'System32\vulkan-1.dll') $root -Force

# 3. Built-in engines when missing: llama.cpp's server from its pinned release (SHA-256 checked,
#    as the installer fetches it), and eSpeak NG copied from a local install.
$engine = Join-Path $root 'runtime\llama'
if (-not (Test-Path (Join-Path $engine 'llama-server.exe'))) {
    $zip = Join-Path $root 'runtime\llama.zip'
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest 'https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-cpu-x64.zip' -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne '44b70b20f3374eec3d16a002beceefef33cc3565678caeb3eea5f6cacba61836') {
        Remove-Item $zip
        throw "llama.cpp's release came damaged (SHA-256); run build.bat again."
    }
    Expand-Archive $zip $engine -Force
    Remove-Item $zip
    # Only the server and what it loads stay (installer::engine_keeps); the release's other tools go.
    $keep = 'llama-server.exe', 'llama-server-impl.dll', 'llama-common.dll', 'llama.dll', 'mtmd.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-cpu*.dll', 'libomp.dll', 'LICENSE*'
    Get-ChildItem $engine -File | Where-Object { $name = $_.Name; -not ($keep | Where-Object { $name -like $_ }) } | Remove-Item -Force
    Write-Host "runtime\llama     llama.cpp b12774 (processor build)"
}
$espeak = Join-Path $root 'runtime\espeak-ng'
if (-not (Test-Path (Join-Path $espeak 'libespeak-ng.dll'))) {
    $installed = Join-Path $env:ProgramFiles 'eSpeak NG'
    if (Test-Path (Join-Path $installed 'libespeak-ng.dll')) {
        robocopy $installed $espeak /E /NFL /NDL /NJH /NJS /NP | Out-Null
        Write-Host "runtime\espeak-ng copied from $installed"
    } else {
        Write-Warning 'runtime\espeak-ng is missing: JAI falls back to its basic built-in phonemizer.'
    }
}
exit 0
