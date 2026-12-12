param(
    [string]$Version = "1.1.0.0",
    [string]$PackageName = "hntu1995.Filo-VisualFileOrganizer",
    [string]$Publisher = "CN=D253D1A8-135B-45EA-BF00-97D5AEB86634",
    [string]$PublisherDisplayName = "hntu1995",
    [string]$ExePath = "",
    [string]$OutDir = "",
    [switch]$SkipTauriBuild,
    [string]$SignPfxPath = "",
    [string]$SignPfxPassword = ""
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $RepoRoot "src-tauri\target\release\filo.exe"
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $RepoRoot "release"
}

if (-not $SkipTauriBuild) {
    Write-Host "Building release binary via Tauri..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    try {
        npm run tauri build
        if ($LASTEXITCODE -ne 0) {
            throw "npm run tauri build failed with exit code $LASTEXITCODE"
        }
    }
    finally {
        Pop-Location
    }
}

if (-not (Test-Path $ExePath)) {
    throw "Release executable not found at '$ExePath'. Run 'npm run tauri build' first or omit -SkipTauriBuild."
}

$ManifestTemplate = Join-Path $RepoRoot "packaging\msix\AppxManifest.xml"
$AssetsDir = Join-Path $RepoRoot "packaging\msix\Assets"
if (-not (Test-Path $ManifestTemplate) -or -not (Test-Path $AssetsDir)) {
    throw "MSIX manifest or Assets directory missing under '$RepoRoot\packaging\msix'."
}

$MakeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "makeappx.exe" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -like "*\x64\makeappx.exe" } |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName

if ([string]::IsNullOrWhiteSpace($MakeAppx)) {
    throw "Could not find x64 makeappx.exe under C:\Program Files (x86)\Windows Kits\10\bin. Install Windows 10/11 SDK."
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$StageDir = Join-Path ([System.IO.Path]::GetTempPath()) ("filo-msix-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "Assets") | Out-Null

try {
    Copy-Item -Path $ExePath -Destination (Join-Path $StageDir "filo.exe") -Force
    Copy-Item -Path (Join-Path $AssetsDir "*") -Destination (Join-Path $StageDir "Assets") -Force

    $ManifestRaw = Get-Content -Path $ManifestTemplate -Raw -Encoding UTF8
    $ManifestRendered = $ManifestRaw `
        -replace "__PACKAGE_NAME__", [System.Security.SecurityElement]::Escape($PackageName) `
        -replace "__PUBLISHER__", [System.Security.SecurityElement]::Escape($Publisher) `
        -replace "__VERSION__", [System.Security.SecurityElement]::Escape($Version) `
        -replace "__PUBLISHER_DISPLAY_NAME__", [System.Security.SecurityElement]::Escape($PublisherDisplayName)

    [System.IO.File]::WriteAllText((Join-Path $StageDir "AppxManifest.xml"), $ManifestRendered, (New-Object System.Text.UTF8Encoding($false)))

    $OutMsix = Join-Path $OutDir ("Filo_" + $Version + "_x64.msix")
    Write-Host "Packing MSIX using $MakeAppx..." -ForegroundColor Cyan
    & $MakeAppx pack /o /d $StageDir /p $OutMsix
    if ($LASTEXITCODE -ne 0) {
        throw "makeappx.exe failed with exit code $LASTEXITCODE"
    }

    if (-not [string]::IsNullOrWhiteSpace($SignPfxPath)) {
        $SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -like "*\x64\signtool.exe" -or $_.FullName -like "*\x86\signtool.exe" } |
            Sort-Object FullName -Descending |
            Select-Object -First 1 -ExpandProperty FullName
        if ([string]::IsNullOrWhiteSpace($SignTool)) {
            throw "signtool.exe not found in Windows SDK."
        }
        $signArgs = @("sign", "/fd", "SHA256", "/f", $SignPfxPath)
        if (-not [string]::IsNullOrWhiteSpace($SignPfxPassword)) {
            $signArgs += @("/p", $SignPfxPassword)
        }
        $signArgs += $OutMsix
        & $SignTool @signArgs
        if ($LASTEXITCODE -ne 0) {
            throw "signtool.exe failed with exit code $LASTEXITCODE"
        }
    }

    Write-Host "Created MSIX package: $OutMsix" -ForegroundColor Green
}
finally {
    if (Test-Path $StageDir) {
        Remove-Item -Recurse -Force -Path $StageDir -ErrorAction SilentlyContinue
    }
}
