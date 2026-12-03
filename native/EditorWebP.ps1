[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $BuildCache
)

$ErrorActionPreference = 'Stop'
$version = '1.6.0'
$archiveName = "libwebp-$version-windows-x64.zip"
$expectedHash = '48886F506B21F62E4661F0F4CBFCA19800897C385128E8902542D29A950C93F1'
$BuildCache = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BuildCache)
$workingDirectory = Join-Path $BuildCache $version
[IO.Directory]::CreateDirectory($workingDirectory) | Out-Null
$source = Join-Path $PSScriptRoot 'EditorWebP.c'
$sourceHash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()
$output = Join-Path $workingDirectory "libwebp-$sourceHash.dll.deflate"
if (Test-Path -LiteralPath $output -PathType Leaf) {
    return $output
}

$archive = Join-Path $workingDirectory $archiveName
if (!(Test-Path -LiteralPath $archive -PathType Leaf)) {
    $temporary = "$archive.download"
    try {
        $uri = "https://storage.googleapis.com/downloads.webmproject.org/releases/webp/$archiveName"
        Invoke-WebRequest -UseBasicParsing -Uri $uri -OutFile $temporary
        if ((Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash -ne $expectedHash) {
            throw 'The downloaded libwebp archive failed SHA-256 verification.'
        }
        Move-Item -LiteralPath $temporary -Destination $archive
    }
    finally {
        if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary }
    }
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expectedHash) {
    throw 'The cached libwebp archive failed SHA-256 verification.'
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($archive)
try {
    $files = @('lib/libwebp.lib', 'lib/libwebpdemux.lib', 'include/webp/decode.h',
        'include/webp/demux.h', 'include/webp/mux_types.h', 'include/webp/types.h')
    foreach ($file in $files) {
        $entry = $zip.GetEntry("libwebp-$version-windows-x64/$file")
        $target = Join-Path $workingDirectory $file
        [IO.Directory]::CreateDirectory((Split-Path -Parent $target)) | Out-Null
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
    }
}
finally {
    $zip.Dispose()
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (!(Test-Path -LiteralPath $vswhere -PathType Leaf)) {
    throw 'Visual Studio Build Tools with the Desktop development with C++ workload is required to link the WebP codec.'
}
$installation = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$installation) {
    throw 'Install the Visual Studio Desktop development with C++ workload to link the WebP codec.'
}
$devShell = Join-Path $installation 'Common7\Tools\Launch-VsDevShell.ps1'
# Build a statically linked DLL with the official encoder, decoder, and animation demuxer.
Push-Location -LiteralPath $workingDirectory
try {
    & $devShell -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Host
    $compileArgs = @('/nologo', '/LD', '/MT', '/O2', '/GL', '/std:c11', '/W4', '/WX', '/Iinclude',
        $source, 'lib/libwebp.lib', 'lib/libwebpdemux.lib', '/link', '/OUT:codec.dll',
        '/EXPORT:WebPGetInfo', '/EXPORT:ScreenShotToolDecodeBGRAInto', '/EXPORT:WebPEncodeLosslessBGRA', '/EXPORT:WebPFree')
    & cl.exe @compileArgs | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "Linking libwebp failed (exit $LASTEXITCODE)." }
    $encoded = [IO.File]::Create("$output.tmp")
    try {
        $compression = [IO.Compression.DeflateStream]::new($encoded, [IO.Compression.CompressionLevel]::Optimal)
        try {
            $raw = [IO.File]::OpenRead((Join-Path $workingDirectory 'codec.dll'))
            try { $raw.CopyTo($compression) }
            finally { $raw.Dispose() }
        }
        finally { $compression.Dispose() }
    }
    finally { $encoded.Dispose() }
    Move-Item -LiteralPath "$output.tmp" -Destination $output
}
finally {
    Pop-Location
}
return $output
