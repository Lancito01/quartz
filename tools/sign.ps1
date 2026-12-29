# Writes what a release says about itself, signed, for Quartz to look for updates by: tools/sign.ps1 -Exe quartz.exe -Version 0.1.7 -Out update.txt
# The private key (P-256, PEM) is in $env:UPDATE_KEY. `crates/core/src/update.rs` reads it, and `crates/platform/src/update.rs` has the public one.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Version, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
if (-not $env:UPDATE_KEY) { throw 'UPDATE_KEY is empty' }
$key = [Security.Cryptography.ECDsa]::Create()
$key.ImportFromPem($env:UPDATE_KEY)
$line = 'quartz {0} {1} {2}' -f $Version, (Get-FileHash $Exe -Algorithm SHA256).Hash.ToLower(), (Get-Item $Exe).Length
$signature = [Convert]::ToHexString($key.SignData([Text.Encoding]::UTF8.GetBytes($line), [Security.Cryptography.HashAlgorithmName]::SHA256))
[IO.File]::WriteAllText($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out), "$line`n$signature`n")
