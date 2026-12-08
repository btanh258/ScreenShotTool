[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Bridge,
    [Parameter(Mandatory)][string] $RustExe,
    [string] $Legacy,
    [string] $Destination
)

$ErrorActionPreference = 'Stop'
$rust = Get-Item -LiteralPath $RustExe
$version = $rust.VersionInfo.FileVersion
$assemblyName = [Reflection.AssemblyName]::GetAssemblyName($Bridge)
if ($assemblyName.Name -cne 'ScreenShotTool-native' -or $assemblyName.Version.ToString(3) -cne $version -or
    $assemblyName.ProcessorArchitecture -ne [Reflection.ProcessorArchitecture]::Amd64) {
    throw 'Bridge does not match the legacy updater assembly checks.'
}
$bundle = [Reflection.Assembly]::LoadFile($Bridge)
$payload = $bundle.GetManifestResourceStream('ScreenShotTool-rust.exe')
$sha = [Security.Cryptography.SHA256]::Create()
try {
    $checksum = [BitConverter]::ToString($sha.ComputeHash($payload)).Replace('-', '')
    if ($checksum -cne (Get-FileHash -LiteralPath $rust.FullName -Algorithm SHA256).Hash) {
        throw 'Bridge embedded payload does not match the packaged Rust executable.'
    }
} finally {
    $payload.Dispose()
    $sha.Dispose()
}

if ($Legacy) {
    Add-Type -AssemblyName System.Net.Http
    Add-Type -WarningAction SilentlyContinue -ReferencedAssemblies 'System.Net.Http.dll' -TypeDefinition @'
using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;

public sealed class ReleaseFixtureHandler : HttpMessageHandler
{
    private readonly string path;

    public ReleaseFixtureHandler(string path) { this.path = path; }

    public static void VerifyDownload(string legacy, string metadata, string bridge, string destination)
    {
        const BindingFlags flags = BindingFlags.NonPublic | BindingFlags.Static;
        Type updater = Assembly.LoadFile(legacy).GetType("ScreenShotToolNative.NativeUpdater", true);
        object release = updater.GetMethod("SelectRelease", flags).Invoke(null, new object[] { metadata });
        if (release == null)
            throw new InvalidDataException("The authentic updater rejected the managed release asset metadata.");
        using (var client = new HttpClient(new ReleaseFixtureHandler(bridge)))
        {
            var download = (Task)updater.GetMethod("Download", flags).Invoke(null,
                new object[] { client, release, destination });
            download.GetAwaiter().GetResult();
        }
    }

    protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancel)
    {
        var response = new HttpResponseMessage(HttpStatusCode.OK);
        response.Content = new StreamContent(File.OpenRead(path));
        return Task.FromResult(response);
    }
}
'@
    $asset = Get-Item -LiteralPath $Bridge
    $assetHash = (Get-FileHash -LiteralPath $asset.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $release = @(@{
        tag_name = "v$version"
        assets = @(@{
            name = 'ScreenShotTool-native.exe'
            size = $asset.Length
            browser_download_url = "https://github.com/btanh258/ScreenShotTool/releases/download/v$version/ScreenShotTool-native.exe"
            digest = "sha256:$assetHash"
        })
    })
    $metadata = ConvertTo-Json -InputObject $release -Depth 5 -Compress
    [ReleaseFixtureHandler]::VerifyDownload($Legacy, $metadata, $Bridge, $Destination)
    if ((Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash.ToLowerInvariant() -cne $assetHash) {
        throw 'The authentic updater failed to stage the managed release bytes.'
    }
}
