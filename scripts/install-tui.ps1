# Windows PowerShell installer for `the-shop` (TUI + CLI --json).
# Usage: irm https://github.com/<owner>/<repo>/releases/latest/download/the-shop-installer.ps1 | iex
param(
    [string]$Repo = "santif/agentic-eng-example-1",
    [string]$Version = "latest",
    [string]$InstallDir = "$env:LOCALAPPDATA\the-shop\bin"
)

$ErrorActionPreference = "Stop"
$Target = "x86_64-pc-windows-msvc"

if ($Version -eq "latest") {
    $release = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
    $Tag = $release.tag_name
} else {
    $Tag = $Version
}

$Archive = "the-shop-$Tag-$Target.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("the-shop-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    Invoke-WebRequest "$BaseUrl/$Archive" -OutFile (Join-Path $TmpDir $Archive)
    Invoke-WebRequest "$BaseUrl/$Archive.sha256" -OutFile (Join-Path $TmpDir "$Archive.sha256")

    $Expected = (Get-Content (Join-Path $TmpDir "$Archive.sha256")).Split(" ")[0].Trim().ToLower()
    $Actual = (Get-FileHash (Join-Path $TmpDir $Archive) -Algorithm SHA256).Hash.ToLower()
    if ($Expected -ne $Actual) {
        throw "SHA-256 checksum mismatch: expected $Expected, got $Actual"
    }

    Expand-Archive -Path (Join-Path $TmpDir $Archive) -DestinationPath $TmpDir -Force
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item (Join-Path $TmpDir "the-shop-$Tag-$Target\the-shop.exe") (Join-Path $InstallDir "the-shop.exe") -Force
    Write-Host "[OK] Installed $(Join-Path $InstallDir 'the-shop.exe')"
} finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
