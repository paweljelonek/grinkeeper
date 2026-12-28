# Builds the installer and the portable zip in dist\.
# Usage: packaging\windows\build.ps1 <rust target> <arch name>
param(
    [Parameter(Mandatory)] [string] $Target,
    [Parameter(Mandatory)] [ValidateSet('x86_64', 'arm64')] [string] $Arch
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot '..\..')

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
$name = "grinkeeper-$version-windows-$Arch"
$allowed = if ($Arch -eq 'arm64') { 'arm64' } else { 'x64compatible' }

# No dependency on the Visual C++ runtime.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --target $Target

New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive -Force -DestinationPath "dist\$name.zip" `
    -Path "target\$Target\release\grinkeeper.exe", LICENSE

$iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
& $iscc /Qp "/DVersion=$version" "/DNumericVersion=$($version.Split('-')[0])" `
    "/DArch=$allowed" "/DTarget=$Target" "/DOutput=$name" packaging\windows\installer.iss
