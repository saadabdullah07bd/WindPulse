param(
    [switch]$SkipInstaller
)

$ErrorActionPreference = "Stop"

$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $Root

function Add-ToolToPathIfPresent {
    param([string]$Dir)
    if ($Dir -and (Test-Path $Dir) -and ($env:PATH -notlike "*$Dir*")) {
        $env:PATH = "$Dir;$env:PATH"
    }
}

Add-ToolToPathIfPresent (Join-Path $env:USERPROFILE ".cargo\bin")
Add-ToolToPathIfPresent "C:\Program Files\nodejs"

function Find-CMake {
    $cmd = Get-Command cmake.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $candidates = @(
        "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe",
        "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe",
        "C:\Program Files\Microsoft Visual Studio\2022\Professional\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe",
        "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe",
        "C:\Program Files\CMake\bin\cmake.exe"
    )
    foreach ($p in $candidates) {
        if (Test-Path $p) { return $p }
    }
    throw "cmake.exe not found. Install Visual Studio C++ Build Tools or CMake."
}

function Find-ISCC {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )
    foreach ($p in $candidates) {
        if (Test-Path $p) { return $p }
    }
    return $null
}

function Invoke-Step {
    param(
        [string]$Title,
        [scriptblock]$Action
    )
    Write-Host ""
    Write-Host "=== $Title ===" -ForegroundColor Cyan
    $global:LASTEXITCODE = 0
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "Step failed ($Title) with exit code $LASTEXITCODE"
    }
}

$CMake = Find-CMake
Write-Host "Using CMake: $CMake"

Invoke-Step "1/5 Building Virtual Camera DLL (vcam-dll)" {
    & $CMake -S "vcam-dll" -B "vcam-dll/build" -A x64
    if ($LASTEXITCODE -ne 0) { return }
    & $CMake --build "vcam-dll/build" --config Release
}

Invoke-Step "2/5 Building Background Camera Service (windpulse-cam-service.exe)" {
    cargo build --release --manifest-path "src-cam-service/Cargo.toml"
}

Invoke-Step "3/5 Building Frontend + Tauri Desktop App (windpulse.exe)" {
    npm run build
    if ($LASTEXITCODE -ne 0) { return }
    cargo build --release --manifest-path "src-tauri/Cargo.toml"
}

Invoke-Step "4/5 Staging Portable App in rust-release\WindPulse" {
    $StageDir = Join-Path $Root "rust-release\WindPulse"
    $StageBin = Join-Path $StageDir "bin"
    $StageVcam = Join-Path $StageDir "vcam"

    New-Item -ItemType Directory -Force -Path $StageDir, $StageBin, $StageVcam | Out-Null

    Copy-Item -Force (Join-Path $Root "src-tauri\target\release\windpulse.exe") (Join-Path $StageDir "WindPulse.exe")
    Copy-Item -Force (Join-Path $Root "src-cam-service\target\release\windpulse-cam-service.exe") (Join-Path $StageDir "windpulse-cam-service.exe")
    Copy-Item -Force (Join-Path $Root "vcam-dll\build\Release\windpulse_vcam.dll") (Join-Path $StageVcam "windpulse_vcam.dll")
    Copy-Item -Force (Join-Path $Root "vcam-dll\build\Release\windpulse_vcam_ds.dll") (Join-Path $StageVcam "windpulse_vcam_ds.dll")

    $WebView2Loader = Get-ChildItem (Join-Path $Root "src-tauri\target\release\build") -Filter "WebView2Loader.dll" -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -like "*\x64\WebView2Loader.dll" } |
        Select-Object -First 1
    if ($WebView2Loader) {
        $DestWebView2 = Join-Path $StageDir "WebView2Loader.dll"
        Copy-Item -Force $WebView2Loader.FullName $DestWebView2
    }

    $RootBin = Join-Path $Root "bin"
    if (Test-Path $RootBin) {
        Copy-Item -Force -Recurse (Join-Path $RootBin "*") $StageBin
    }
    $AssetModel = Join-Path $Root "src-cam-service\assets\selfie_segmentation.onnx"
    if (Test-Path $AssetModel) {
        Copy-Item -Force $AssetModel (Join-Path $StageBin "selfie_segmentation.onnx")
    }
    $AssetBgs = Join-Path $Root "src-cam-service\assets\backgrounds"
    if (Test-Path $AssetBgs) {
        $StageBgs = Join-Path $StageBin "backgrounds"
        New-Item -ItemType Directory -Force -Path $StageBgs | Out-Null
        Copy-Item -Force (Join-Path $AssetBgs "*") $StageBgs
    }

    # ZIP format only supports timestamps between 1980 and 2099 (e.g. WebView2Loader.dll from crate build can be 1973).
    $Now = Get-Date
    Get-ChildItem -Path $StageDir -Recurse -File | Where-Object {
        $_.LastWriteTime.Year -lt 1980 -or $_.LastWriteTime.Year -gt 2099
    } | ForEach-Object {
        $_.LastWriteTime = $Now
    }

    $OutputDir = Join-Path $Root "output-release"
    New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

    $PortableZip = Join-Path $OutputDir "WindPulseV2.portablex64.zip"
    if (Test-Path $PortableZip) {
        Remove-Item -Force $PortableZip
    }
    Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $PortableZip -CompressionLevel Optimal
    Write-Host "Portable ZIP written: $PortableZip"
}

if (-not $SkipInstaller) {
    $ISCC = Find-ISCC
    if ($ISCC -and (Test-Path (Join-Path $Root "installer.iss"))) {
        Invoke-Step "5/5 Building Windows Installer (Inno Setup)" {
            & $ISCC (Join-Path $Root "installer.iss")
        }
    } else {
        Write-Host ""
        Write-Host "=== 5/5 Skipped Installer (ISCC.exe not found) ===" -ForegroundColor Yellow
    }
}

Write-Host ""
Write-Host "Build completed successfully!" -ForegroundColor Green
Write-Host "  Runnable EXE : $Root\rust-release\WindPulse\WindPulse.exe"
Write-Host "  Cam Service  : $Root\rust-release\WindPulse\windpulse-cam-service.exe"
Write-Host "  Virtual Cam  : $Root\rust-release\WindPulse\vcam\windpulse_vcam.dll (Win11) / windpulse_vcam_ds.dll (Win10)"
Write-Host "  Portable ZIP : $Root\output-release\WindPulseV2.portablex64.zip"
if (Test-Path "$Root\output-release\WindPulseV2.0.Setupx64.exe") {
    Write-Host "  Setup EXE    : $Root\output-release\WindPulseV2.0.Setupx64.exe"
}
