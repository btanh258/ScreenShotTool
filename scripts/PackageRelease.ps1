[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')]
    [string] $Tag,
    [Parameter(Mandatory)]
    [string] $RustExe,
    [Parameter(Mandatory)]
    [string] $OutputDirectory,
    [string] $NativeBridgeExe,
    [switch] $PythonMigration
)

$ErrorActionPreference = 'Stop'
$version = [version] $Tag.Substring(1)
$root = Split-Path -Parent $PSScriptRoot
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if (Test-Path -LiteralPath $output) {
    throw "The release directory already exists: $output"
}

function Get-ReleaseExecutable([string] $Path) {
    $exe = Get-Item -LiteralPath $Path
    if ($exe.PSIsContainer -or $exe.Length -le 0 -or $exe.Length -gt 64MB) {
        throw "Invalid executable size: $Path"
    }
    $versionInfo = $exe.VersionInfo
    $fileVersion = [version]::new($versionInfo.FileMajorPart, $versionInfo.FileMinorPart, $versionInfo.FileBuildPart)
    if ($fileVersion -ne $version -or $versionInfo.FilePrivatePart -ne 0) {
        throw "$Path has version $($versionInfo.FileVersion), expected $version."
    }

    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($exe.FullName))
    try {
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Missing DOS signature: $Path" }
        $reader.BaseStream.Position = 0x3C
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw "Expected an x64 Windows executable: $Path"
        }
    } finally {
        $reader.Dispose()
    }
    return $exe
}

$rust = Get-ReleaseExecutable $RustExe
if ($rust.VersionInfo.OriginalFilename -cne 'ScreenShotTool-rust.exe') {
    throw 'The Rust executable is missing its expected version resource identity.'
}
if ($NativeBridgeExe) {
    $bridge = Get-ReleaseExecutable $NativeBridgeExe
    $assembly = [Reflection.AssemblyName]::GetAssemblyName($bridge.FullName)
    if ($assembly.Name -cne 'ScreenShotTool-native' -or $assembly.Version -ne [version] "$version.0") {
        throw 'The native bridge does not match the assembly identity required by the old updater.'
    }
}

$parent = Split-Path -Parent $output
[IO.Directory]::CreateDirectory($parent) | Out-Null
$staging = Join-Path $parent ('.sst-package-' + [guid]::NewGuid().ToString('N'))
$files = Join-Path $staging 'assets'
[IO.Directory]::CreateDirectory($files) | Out-Null
try {
    $name = 'ScreenShotTool-rust.exe'
    $license = 'ScreenShotTool-rust-LICENSE.txt'
    $names = @($name, $license)
    Copy-Item -LiteralPath $rust.FullName -Destination (Join-Path $files $name)
    $rustHash = (Get-FileHash -LiteralPath $rust.FullName -Algorithm SHA256).Hash
    if ((Get-FileHash -LiteralPath (Join-Path $files $name) -Algorithm SHA256).Hash -ne $rustHash) {
        throw 'The staged Rust executable differs from the input.'
    }
    $notices = foreach ($file in @('LICENSE', 'rust/assets/image-webp-LICENSE-MIT')) {
        Get-Content -LiteralPath (Join-Path $root $file) -Raw
    }
    $notices -join "`n" | Set-Content -LiteralPath (Join-Path $files $license) -Encoding utf8

    if ($NativeBridgeExe) {
        $nativeName = 'ScreenShotTool-native.exe'
        Copy-Item -LiteralPath $bridge.FullName -Destination (Join-Path $files $nativeName)
        $names += $nativeName
    }
    if ($PythonMigration) {
        $alias = 'ScreenShotTool.exe'
        $zip = "ScreenShotTool-$Tag.zip"
        $folder = Join-Path $staging 'ScreenShotTool'
        $internal = Join-Path $folder '_internal'
        [IO.Directory]::CreateDirectory($internal) | Out-Null
        Set-Content -LiteralPath (Join-Path $internal 'rust-migration.txt') -Encoding ascii -Value @(
            'Compatibility folder for the legacy ScreenShotTool updater.'
            'The Rust application is self-contained.'
        )
        Copy-Item -LiteralPath $rust.FullName -Destination (Join-Path $files $alias)
        Copy-Item -LiteralPath $rust.FullName -Destination (Join-Path $folder $alias)
        Compress-Archive -LiteralPath $folder -DestinationPath (Join-Path $files $zip)

        $unpacked = Join-Path $staging 'verify'
        Expand-Archive -LiteralPath (Join-Path $files $zip) -DestinationPath $unpacked
        if (!(Test-Path -LiteralPath (Join-Path $unpacked 'ScreenShotTool/_internal/rust-migration.txt') -PathType Leaf)) {
            throw 'The archive is missing the onedir updater compatibility folder.'
        }
        foreach ($copy in @((Join-Path $files $alias), (Join-Path $unpacked "ScreenShotTool/$alias"))) {
            if ((Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash -ne $rustHash) {
                throw "The compatibility executable differs from the Rust build: $copy"
            }
        }
        $names += @($alias, $zip)
    }

    $sums = foreach ($name in $names) {
        $asset = Get-Item -LiteralPath (Join-Path $files $name)
        $hash = (Get-FileHash -LiteralPath $asset.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Write-Host "$name SHA-256 $hash ($($asset.Length) bytes)"
        "$hash  $name"
    }
    Set-Content -LiteralPath (Join-Path $files 'SHA256SUMS.txt') -Value $sums -Encoding ascii
    [IO.Directory]::Move($files, $output)
} finally {
    $scratch = Get-Item -LiteralPath $staging
    if ($scratch.FullName -ine $staging -or (Split-Path -Parent $scratch.FullName) -ine $parent -or
        ($scratch.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Unexpected packaging workspace: $($scratch.FullName)"
    }
    Remove-Item -LiteralPath $scratch.FullName -Recurse -Force
}
