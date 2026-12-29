<#
.SYNOPSIS
  Build, Authenticode-sign (Windows SmartScreen), hash (SHA256SUMS.txt), and optionally publish Rust PDF to GitHub Releases.

.DESCRIPTION
  Supports two official Windows code-signing modes so Windows SmartScreen trusts your builds immediately:
    1. Microsoft Azure Trusted Signing (recommended for solo developers — instant SmartScreen trust):
       .\scripts\sign-and-release.ps1 -TrustedSigningDlib "C:\path\Azure.CodeSigning.Dlib.dll" -TrustedSigningMetadata "C:\path\metadata.json"
    2. Standard Authenticode EV/OV .pfx certificate:
       .\scripts\sign-and-release.ps1 -PfxPath "C:\path\cert.pfx" -PfxPassword "secret"
    3. Unsigned local build + SHA256SUMS.txt (for personal testing):
       .\scripts\sign-and-release.ps1

  Add -PublishGitHub -Repo "username/rust-pdf" to upload the installer + SHA256SUMS.txt directly to GitHub Releases via `gh`.
#>
[CmdletBinding()]
param(
    [string]$PfxPath = $env:RUSTPDF_PFX_PATH,
    [string]$PfxPassword = $env:RUSTPDF_PFX_PASSWORD,
    [string]$TrustedSigningDlib = $env:AZURE_TRUSTED_SIGNING_DLIB,
    [string]$TrustedSigningMetadata = $env:AZURE_TRUSTED_SIGNING_METADATA,
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [switch]$SkipBuild,
    [switch]$PublishGitHub,
    [string]$Repo = $env:RUSTPDF_GITHUB_REPO,
    [switch]$Prerelease
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

# Ensure Scoop MinGW & Inno Setup are on PATH if installed
$extraPaths = @(
    "$env:USERPROFILE\scoop\apps\mingw\current\bin",
    "$env:USERPROFILE\scoop\apps\inno-setup\current"
) | Where-Object { Test-Path $_ }
if ($extraPaths.Count -gt 0) {
    $env:PATH = ($extraPaths -join ";") + ";" + $env:PATH
}

# Read version from Cargo.toml
$cargoText = Get-Content -Raw -Encoding UTF8 (Join-Path $Root "Cargo.toml")
if ($cargoText -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw "Could not parse version from Cargo.toml"
}
$Version = $Matches[1]
Write-Host "=== Rust PDF v$Version Release Pipeline ===" -ForegroundColor Cyan

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kits = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1
    if ($kits) { return $kits.FullName }
    throw "signtool.exe not found. Install Windows 10/11 SDK (Signing Tools for Desktop Apps)."
}

function Invoke-CodeSign([string]$TargetPath) {
    if ($TrustedSigningDlib -and $TrustedSigningMetadata) {
        $signtool = Find-SignTool
        Write-Host "Signing with Azure Trusted Signing: $TargetPath" -ForegroundColor Green
        & $signtool sign /v /debug /fd SHA256 /tr "http://timestamp.acs.microsoft.com" /td SHA256 /dlib $TrustedSigningDlib /dmdf $TrustedSigningMetadata $TargetPath
        if ($LASTEXITCODE -ne 0) { throw "Azure Trusted Signing failed for $TargetPath" }
    } elseif ($PfxPath) {
        $signtool = Find-SignTool
        Write-Host "Signing with PFX certificate: $TargetPath" -ForegroundColor Green
        $argsList = @("sign", "/fd", "SHA256", "/tr", $TimestampUrl, "/td", "SHA256", "/f", $PfxPath)
        if ($PfxPassword) { $argsList += @("/p", $PfxPassword) }
        $argsList += $TargetPath
        & $signtool @argsList
        if ($LASTEXITCODE -ne 0) { throw "Authenticode PFX signing failed for $TargetPath" }
    } else {
        Write-Host "Skipping Authenticode code signing (no certificate parameters supplied)." -ForegroundColor Yellow
    }
}

# 1. Build Release Binary
if (-not $SkipBuild) {
    Write-Host "Building target\release\RustPDF.exe..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
}

$ExePath = Join-Path $Root "target\release\RustPDF.exe"
if (-not (Test-Path $ExePath)) { throw "Missing $ExePath" }

# 2. Sign RustPDF.exe BEFORE Inno Setup bundles it
Invoke-CodeSign $ExePath

# 3. Compile Inno Setup Installer
Write-Host "Packaging Inno Setup installer..." -ForegroundColor Cyan
iscc (Join-Path $Root "installer\RustPDF.iss")
if ($LASTEXITCODE -ne 0) { throw "iscc failed" }

$InstallerName = "RustPDF-Setup-$Version-x64.exe"
$InstallerPath = Join-Path $Root "dist\$InstallerName"
if (-not (Test-Path $InstallerPath)) { throw "Expected installer not found at $InstallerPath" }

# 4. Sign Setup Installer
Invoke-CodeSign $InstallerPath

# 5. Generate SHA256SUMS.txt (automatically verified by Rust PDF's in-app updater!)
$hash = (Get-FileHash -Algorithm SHA256 -Path $InstallerPath).Hash.ToLowerInvariant()
$shaFile = Join-Path $Root "dist\SHA256SUMS.txt"
"$hash  $InstallerName" | Set-Content -Encoding ASCII -NoNewline $shaFile
Write-Host "Generated $shaFile" -ForegroundColor Green
Write-Host "  $hash  $InstallerName"

# 6. Verify final Authenticode status
$sig = Get-AuthenticodeSignature -FilePath $InstallerPath
Write-Host "Installer Authenticode Status: $($sig.Status)" -ForegroundColor Cyan

# 7. Optional GitHub Release publication
if ($PublishGitHub) {
    if (-not $Repo) { throw "Pass -Repo 'username/rust-pdf' (or set RUSTPDF_GITHUB_REPO) to publish to GitHub Releases." }
    $gh = Get-Command gh -ErrorAction SilentlyContinue
    if (-not $gh) { throw "GitHub CLI (gh) is not installed. Install with: scoop install gh" }

    $tag = "v$Version"
    $ghArgs = @("release", "create", $tag, $InstallerPath, $shaFile, "--repo", $Repo, "--title", "Rust PDF $tag", "--generate-notes")
    if ($Prerelease) { $ghArgs += "--prerelease" }

    Write-Host "Publishing $tag to GitHub Releases ($Repo)..." -ForegroundColor Cyan
    & gh @ghArgs
    if ($LASTEXITCODE -ne 0) { throw "gh release create failed" }
    Write-Host "Published $tag successfully! Users will receive it directly inside Rust PDF." -ForegroundColor Green
}
