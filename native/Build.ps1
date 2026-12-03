[CmdletBinding()]
param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')]
    [string] $Version = '1.5.0',
    [string] $OutputDirectory = (Join-Path $PSScriptRoot '..\dist\native'),
    [switch] $EditorSmoke,
    [switch] $CaptureSmoke,
    [switch] $AppSmoke
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$OutputDirectory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$buildCache = Join-Path $repo 'build\native'
[IO.Directory]::CreateDirectory($OutputDirectory) | Out-Null
[IO.Directory]::CreateDirectory($buildCache) | Out-Null

$dotnet = Get-Command dotnet -ErrorAction Stop
$sdk = & $dotnet.Source --list-sdks | Select-Object -Last 1
if ($sdk -notmatch '^([^ ]+) \[(.+)\]$') { throw 'A .NET SDK with the Roslyn C# compiler is required.' }
$compiler = Join-Path $Matches[2] "$($Matches[1])\Roslyn\bincore\csc.dll"
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
if (!(Test-Path -LiteralPath (Join-Path $framework 'System.Windows.Forms.dll'))) {
    throw 'Windows with .NET Framework 4.8 or newer is required.'
}

$versionSource = Join-Path $buildCache "BuildVersion-$Version.cs"
[IO.File]::WriteAllText($versionSource, "namespace ScreenShotToolNative { internal static class BuildVersion { internal const string Value = `"$Version`"; } }")
$webp = & (Join-Path $PSScriptRoot 'EditorWebP.ps1') -BuildCache (Join-Path $buildCache 'webp')
$license = Join-Path $PSScriptRoot 'EditorWebPLicense.txt'
$output = Join-Path $OutputDirectory 'ScreenShotTool-native.exe'
$references = @('mscorlib', 'System', 'System.Core', 'System.Drawing', 'System.Windows.Forms', 'System.Net.Http', 'System.Web.Extensions', 'System.Xml', 'Accessibility') |
    ForEach-Object { '/reference:' + (Join-Path $framework "$_.dll") }
$sources = Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.cs' -File | Sort-Object Name | Select-Object -ExpandProperty FullName
$compilerArgs = @(
    '/nologo', '/noconfig', '/nostdlib+', '/warnaserror+',
    '/platform:x64', '/optimize+', '/deterministic+', '/langversion:7.3', '/utf8output',
    ('/win32manifest:' + (Join-Path $PSScriptRoot 'ScreenShotTool.manifest')),
    ('/win32icon:' + (Join-Path $repo 'icon_ScreenShotTool.ico')),
    "/resource:$webp,ScreenShotToolNative.libwebp.dll", "/resource:$license,ScreenShotToolNative.EditorWebPLicense.txt"
) + $references + $sources + @($versionSource)
& $dotnet.Source $compiler @compilerArgs '/target:winexe' '/main:ScreenShotToolNative.Program' "/out:$output" | Out-Host
if ($LASTEXITCODE -ne 0) { throw "ScreenShotTool build failed (exit $LASTEXITCODE)." }
Copy-Item -LiteralPath $license -Destination (Join-Path $OutputDirectory 'ScreenShotTool-native-LICENSE.txt') -Force
Get-Item -LiteralPath $output

function Invoke-Smoke([string] $Name, [string] $Source) {
    $smokeOutput = Join-Path $buildCache "ScreenShotTool.$Name.exe"
    $smokeSource = Join-Path $repo $Source
    & $dotnet.Source $compiler @compilerArgs '/target:exe' "/main:ScreenShotToolNative.$Name" "/out:$smokeOutput" $smokeSource | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$Name harness build failed (exit $LASTEXITCODE)." }
    & $smokeOutput
    if ($LASTEXITCODE -ne 0) { throw "$Name harness failed (exit $LASTEXITCODE)." }
}

if ($EditorSmoke) { Invoke-Smoke 'EditorSmoke' 'tests\EditorSmoke.cs' }
if ($CaptureSmoke) { Invoke-Smoke 'CaptureSmoke' 'tests\native\CaptureSmoke.cs' }
if ($AppSmoke) { Invoke-Smoke 'AppSmoke' 'tests\native\AppSmoke.cs' }
