[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string] $Tag,
    [string] $NativeExe = (Join-Path $PSScriptRoot '..\dist\native\ScreenShotTool-native.exe'),
    [string] $OutputDirectory = (Join-Path $PSScriptRoot "..\dist\release\$Tag"),
    [switch] $RequireSignature
)

$ErrorActionPreference = 'Stop'
$OutputDirectory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$native = Get-Item -LiteralPath $NativeExe
if ($native.VersionInfo.FileVersion -ne $Tag.Substring(1)) {
    throw "Native EXE version $($native.VersionInfo.FileVersion) does not match release $Tag."
}
if ($RequireSignature -and (Get-AuthenticodeSignature -LiteralPath $native.FullName).Status -ne 'Valid') {
    throw 'The native release requires a valid Authenticode signature.'
}

$nativeName = 'ScreenShotTool-native.exe'
$legacyName = 'ScreenShotTool.exe'
$licenseName = 'ScreenShotTool-native-LICENSE.txt'
$zipName = "ScreenShotTool-$Tag.zip"
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('sst-release-' + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $scratch 'ScreenShotTool'
try {
    $internal = Join-Path $folder '_internal'
    [IO.Directory]::CreateDirectory($internal) | Out-Null
    [IO.Directory]::CreateDirectory($OutputDirectory) | Out-Null
    $nativeOutput = Join-Path $OutputDirectory $nativeName
    $legacyOutput = Join-Path $OutputDirectory $legacyName
    if ($native.FullName -ine $nativeOutput) {
        Copy-Item -LiteralPath $native.FullName -Destination $nativeOutput -Force
    }
    Copy-Item -LiteralPath $native.FullName -Destination $legacyOutput -Force
    Copy-Item -LiteralPath $native.FullName -Destination (Join-Path $folder $legacyName)
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'EditorWebPLicense.txt') -Destination (Join-Path $OutputDirectory $licenseName) -Force
    Set-Content -LiteralPath (Join-Path $internal 'native-migration.txt') -Encoding ascii -Value @(
        'Compatibility folder for the legacy ScreenShotTool updater.'
        'The native executable uses the Windows .NET Framework and needs no files in this folder.'
    )

    $stagedArchive = Join-Path $scratch $zipName
    Compress-Archive -LiteralPath $folder -DestinationPath $stagedArchive
    $unpacked = Join-Path $scratch 'verify'
    Expand-Archive -LiteralPath $stagedArchive -DestinationPath $unpacked
    $zipExe = Join-Path $unpacked "ScreenShotTool\$legacyName"
    $zipMarker = Join-Path $unpacked 'ScreenShotTool\_internal\native-migration.txt'
    if (!(Test-Path -LiteralPath $zipMarker -PathType Leaf)) {
        throw 'The archive is missing the legacy onedir compatibility folder.'
    }
    $hash = (Get-FileHash -LiteralPath $native.FullName -Algorithm SHA256).Hash
    foreach ($copy in @($nativeOutput, $legacyOutput, $zipExe)) {
        if ((Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash -ne $hash) {
            throw "The packaged executable $copy differs from the native build."
        }
    }
    Copy-Item -LiteralPath $stagedArchive -Destination (Join-Path $OutputDirectory $zipName) -Force

    $sums = foreach ($name in @($nativeName, $legacyName, $zipName, $licenseName)) {
        $path = Join-Path $OutputDirectory $name
        $assetHash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        $assetSize = (Get-Item -LiteralPath $path).Length
        Write-Host "$name SHA-256 $assetHash ($assetSize bytes)"
        "$assetHash  $name"
    }
    Set-Content -LiteralPath (Join-Path $OutputDirectory 'SHA256SUMS.txt') -Value $sums -Encoding ascii
}
finally {
    if ([IO.Directory]::Exists($scratch)) {
        [IO.Directory]::Delete($scratch, $true)
    }
}
