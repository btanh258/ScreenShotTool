[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')]
    [string] $Version,
    [Parameter(Mandatory)]
    [string] $RustExe,
    [Parameter(Mandatory)]
    [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
$rust = Get-Item -LiteralPath $RustExe
if ($rust.VersionInfo.OriginalFilename -cne 'ScreenShotTool-rust.exe' -or $rust.VersionInfo.FileVersion -cne $Version) {
    throw 'The embedded payload must be the canonical Rust executable for this release.'
}
$hash = (Get-FileHash -LiteralPath $rust.FullName -Algorithm SHA256).Hash
$outputFolder = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
[IO.Directory]::CreateDirectory($outputFolder) | Out-Null
$output = Join-Path $outputFolder 'ScreenShotTool-native.exe'
$dotnet = (Get-Command dotnet -ErrorAction Stop).Source
$sdk = & $dotnet --list-sdks | Select-Object -Last 1
if ($sdk -notmatch '^([^ ]+) \[(.+)\]$') { throw 'A .NET SDK with Roslyn is required.' }
$compiler = Join-Path $Matches[2] "$($Matches[1])\Roslyn\bincore\csc.dll"
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$versionSource = [IO.Path]::GetTempFileName()
try {
    [IO.File]::WriteAllText($versionSource, @"
namespace ScreenShotToolMigration
{
    internal static class Build
    {
        internal const string Version = "$Version";
        internal const string Sha256 = "$hash";
    }
}
"@)
    $references = @('mscorlib', 'System', 'System.Core', 'System.Windows.Forms') |
        ForEach-Object { '/reference:' + (Join-Path $framework "$_.dll") }
    $root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $compile = @(
        '/nologo', '/noconfig', '/nostdlib+', '/warnaserror+', '/platform:x64',
        '/optimize+', '/deterministic+', '/langversion:7.3', '/utf8output', '/target:winexe',
        ('/win32manifest:' + (Join-Path $root 'rust\ScreenShotTool.manifest')),
        ('/win32icon:' + (Join-Path $root 'icon_ScreenShotTool.ico')),
        "/resource:$($rust.FullName),ScreenShotTool-rust.exe", "/out:$output"
    ) + $references + @((Join-Path $PSScriptRoot 'Bridge.cs'), $versionSource)
    & $dotnet $compiler @compile | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "The migration bridge build failed (exit $LASTEXITCODE)." }
} finally {
    Remove-Item -LiteralPath $versionSource -Force
}

$identity = [Reflection.AssemblyName]::GetAssemblyName($output)
$bridge = [IO.File]::ReadAllBytes($output)
$peOffset = [BitConverter]::ToInt32($bridge, 0x3c)
$machine = [BitConverter]::ToUInt16($bridge, $peOffset + 4)
if ($identity.Name -cne 'ScreenShotTool-native' -or $identity.Version.ToString(3) -cne $Version -or $machine -ne 0x8664) {
    throw 'The bridge does not have the expected .NET assembly identity.'
}
Get-Item -LiteralPath $output
