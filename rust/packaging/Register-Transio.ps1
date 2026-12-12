# Optional per-user URL registration for the portable Windows build.
[CmdletBinding()]
param([switch]$Unregister)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'Transio.exe'
$scheme = 'transio'
$root = "HKCU:\Software\Classes\$scheme"
$command = "$root\shell\open\command"
$launch = '"{0}" "%1"' -f $exe
if (Test-Path -LiteralPath $root) {
    if (!(Test-Path -LiteralPath $command) -or (Get-Item -LiteralPath $command).GetValue('') -ne $launch) {
        throw "Another application owns the $scheme URL scheme."
    }
    if ($Unregister) {
        Remove-Item -LiteralPath $root -Recurse
    }
    return
}
if ($Unregister) { return }
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Extract Transio before running this script.' }
New-Item -Path $root -Value 'URL:Transio' | Out-Null
try {
    New-ItemProperty -LiteralPath $root -Name 'URL Protocol' -Value '' | Out-Null
    New-Item -Path $command -Force -Value $launch | Out-Null
} catch {
    Remove-Item -LiteralPath $root -Recurse
    throw
}
