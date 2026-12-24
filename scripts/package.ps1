# Builds Rust-Z in release mode and packages the two executables with the
# documentation into dist\rust-z-v<version>-windows-x86_64.zip
#
# Usage:
#   .\scripts\package.ps1            # cargo build --release + package
#   .\scripts\package.ps1 -NoBuild   # package the existing target\release binaries
param(
    [switch]$NoBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw 'Impossible de lire la version dans Cargo.toml'
    }
    $version = $Matches[1]
    $targetName = "rust-z-v$version-windows-x86_64"

    if (-not $NoBuild) {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release a echoue' }
    }

    $release = Join-Path $root 'target\release'
    $gui = Join-Path $release 'rust-z.exe'
    $cli = Join-Path $release 'rust-z-cli.exe'
    foreach ($file in @($gui, $cli)) {
        if (-not (Test-Path $file)) { throw "Binaire introuvable : $file (lancez sans -NoBuild)" }
    }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null

    $stage = Join-Path ([System.IO.Path]::GetTempPath()) ("rust-z-package-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    try {
        Copy-Item $gui (Join-Path $stage 'rust-z.exe')
        Copy-Item $cli (Join-Path $stage 'rust-z-cli.exe')
        Copy-Item (Join-Path $root 'README.md') $stage
        Copy-Item (Join-Path $root 'LICENSE') $stage

        $zip = Join-Path $dist "$targetName.zip"
        if (Test-Path $zip) { Remove-Item $zip -Force }
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal

        $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
        $size = [math]::Round((Get-Item $zip).Length / 1KB, 1)
        Write-Output "Archive   : $zip"
        Write-Output "Taille    : $size Ko"
        Write-Output "SHA-256   : $hash"
    }
    finally {
        Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
finally {
    Pop-Location
}
