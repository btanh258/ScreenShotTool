[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')]
    [string] $Tag,
    [Parameter(Mandatory)]
    [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

$assets = @{}
$required = @('ScreenShotTool-rust.exe', 'ScreenShotTool-rust-LICENSE.txt')
$allowed = $required + @('ScreenShotTool-native.exe', 'ScreenShotTool.exe', "ScreenShotTool-$Tag.zip")
$manifest = Get-Item -LiteralPath (Join-Path $OutputDirectory 'SHA256SUMS.txt')
foreach ($line in (Get-Content -LiteralPath $manifest.FullName)) {
    if ($line -cnotmatch '^([a-f0-9]{64})  ([A-Za-z0-9][A-Za-z0-9.-]+)$') {
        throw "Invalid checksum line: $line"
    }
    $hash, $name = $Matches[1], $Matches[2]
    if ($name -cnotin $allowed -or $assets.ContainsKey($name)) {
        throw "Unexpected or duplicate asset: $name"
    }
    $file = Get-Item -LiteralPath (Join-Path $OutputDirectory $name)
    if ((Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ine $hash) {
        throw "The local checksum changed for $name."
    }
    $assets[$name] = @{ File = $file; Digest = "sha256:$hash" }
}
foreach ($name in $required) {
    if (!$assets.ContainsKey($name)) { throw "Missing required asset: $name" }
}
if ($assets.ContainsKey('ScreenShotTool.exe') -ne $assets.ContainsKey("ScreenShotTool-$Tag.zip")) {
    throw 'The Python migration requires both compatibility assets.'
}
$manifestHash = (Get-FileHash -LiteralPath $manifest.FullName -Algorithm SHA256).Hash
$assets[$manifest.Name] = @{ File = $manifest; Digest = "sha256:$manifestHash" }

function Read-Release {
    $result = gh release view $Tag --json 'isDraft,isPrerelease,assets' 2>$null
    if ($LASTEXITCODE -eq 0) {
        $result | ConvertFrom-Json
    }
}

function Confirm-ReleaseAssets($Release) {
    if ($Release.isPrerelease -or @($Release.assets).Count -ne $assets.Count) {
        throw "The draft or release for $Tag does not have the expected asset inventory."
    }
    foreach ($name in $assets.Keys) {
        $local = $assets[$name]
        $remote = @($Release.assets | Where-Object name -CEQ $name)
        if ($remote.Count -ne 1 -or $remote[0].state -ne 'uploaded' -or
            $remote[0].size -ne $local.File.Length -or $remote[0].digest -ine $local.Digest) {
            throw "The uploaded asset $name failed size or SHA-256 verification."
        }
    }
}

$release = Read-Release
if ($release -and !$release.isDraft) {
    Confirm-ReleaseAssets $release
    Write-Host "Release $Tag is already public with the expected assets."
    return
}
if (!$release) {
    $notes = Join-Path (Split-Path -Parent $PSScriptRoot) "docs/releases/$Tag.md"
    $notesArgs = if (Test-Path -LiteralPath $notes -PathType Leaf) { @('--notes-file', $notes) }
        else { @('--generate-notes') }
    gh release create $Tag --verify-tag --draft --title $Tag @notesArgs
    if ($LASTEXITCODE -ne 0) { throw "Could not create the draft for $Tag." }
    $release = Read-Release
}
if (!$release -or !$release.isDraft -or $release.isPrerelease) {
    throw "Release $Tag is not a stable draft."
}
foreach ($asset in $release.assets) {
    if ($asset.name -cnotin $assets.Keys) {
        throw "The draft contains an unexpected asset: $($asset.name)"
    }
}
foreach ($name in ($assets.Keys | Sort-Object)) {
    gh release upload $Tag $assets[$name].File.FullName --clobber
    if ($LASTEXITCODE -ne 0) { throw "Could not upload $name. The release remains a draft." }
}

$draft = Read-Release
if (!$draft -or !$draft.isDraft) { throw "Release $Tag is not a verifiable draft." }
Confirm-ReleaseAssets $draft
gh release edit $Tag --verify-tag --draft=false --latest
if ($LASTEXITCODE -ne 0) { throw "Could not publish the verified draft for $Tag." }
