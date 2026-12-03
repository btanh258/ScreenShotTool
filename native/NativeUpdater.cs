using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal static class NativeUpdater
    {
        internal const string AssetName = "ScreenShotTool-native.exe";
        internal const string RepositoryUrl = "https://github.com/btanh258/ScreenShotTool";
        private const string ApiUrl = "https://api.github.com/repos/btanh258/ScreenShotTool/releases?per_page=30";
        private const string StagePrefix = ".sst-native-update-";
        private const string Title = "Kiểm tra cập nhật";
        private const int MaxAssetSize = 64 * 1024 * 1024;

        internal sealed class Release
        {
            internal Version Version;
            internal string Url, Digest;
            internal long Size;
        }

        internal static async Task<bool> Check(AppSettings settings)
        {
            string stage = null;
            try
            {
                using (var client = new HttpClient { Timeout = TimeSpan.FromSeconds(60) })
                {
                    client.DefaultRequestHeaders.UserAgent.ParseAdd("ScreenShotTool-native/" + Program.VersionText);
                    client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
                    var current = new Version(Program.VersionText);
                    Release release;
                    using (var response = await client.GetAsync(ApiUrl))
                    {
                        if (response.StatusCode == HttpStatusCode.NotFound)
                        {
                            Inform("Không tìm thấy bản phát hành công khai của ScreenShotTool.");
                            return false;
                        }
                        if (response.StatusCode == HttpStatusCode.Forbidden || (int)response.StatusCode == 429)
                        {
                            Inform("GitHub đang giới hạn yêu cầu cập nhật. Hãy thử lại sau.");
                            return false;
                        }
                        response.EnsureSuccessStatusCode();
                        release = SelectRelease(await response.Content.ReadAsStringAsync());
                    }
                    if (release == null)
                    {
                        if (MessageBox.Show("Chưa có bản phát hành tương thích với ScreenShotTool native. Mở trang phát hành?", Title,
                            MessageBoxButtons.YesNo, MessageBoxIcon.Information) == DialogResult.Yes)
                            OpenBrowser(RepositoryUrl + "/releases", settings);
                        return false;
                    }
                    if (release.Version <= current)
                    {
                        Inform("Bạn đang dùng bản mới nhất (" + current + ").");
                        return false;
                    }
                    if (MessageBox.Show("Bản hiện tại " + current + "\nBản mới " + release.Version + "\n\nTải, cài đặt và khởi động lại ngay bây giờ?",
                        Title, MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes)
                        return false;

                    string target = Application.ExecutablePath;
                    stage = Path.Combine(Path.GetDirectoryName(target), StagePrefix + Guid.NewGuid().ToString("N"));
                    Directory.CreateDirectory(stage);
                    await Download(client, release, Path.Combine(stage, "replacement.exe"));
                    using (Process helper = PrepareHelper(stage, target, Process.GetCurrentProcess().Id)) { }
                    stage = null;
                    return true;
                }
            }
            catch (Exception error)
            {
                settings.Log("Cập nhật thất bại. " + error.Message);
                MessageBox.Show("Không cập nhật được ScreenShotTool.\n\n" + error.Message, Title, MessageBoxButtons.OK, MessageBoxIcon.Error);
                return false;
            }
            finally
            {
                if (stage != null)
                    TryDelete(stage);
            }
        }

        internal static Release SelectRelease(string json)
        {
            var releases = new JavaScriptSerializer().Deserialize<object[]>(json);
            Release latest = null;
            foreach (object candidate in releases ?? Array.Empty<object>())
            {
                var entry = candidate as Dictionary<string, object>;
                if (entry == null || Equals(true, Read(entry, "draft")) || Equals(true, Read(entry, "prerelease")))
                    continue;
                string tag = Read(entry, "tag_name") as string;
                Version version;
                if (tag == null || !Regex.IsMatch(tag, @"^v?[0-9]+\.[0-9]+\.[0-9]+$") || !Version.TryParse(tag.TrimStart('v'), out version)
                    || (latest != null && latest.Version >= version))
                    continue;

                var assets = Read(entry, "assets") as System.Collections.IEnumerable;
                if (assets == null)
                    continue;
                foreach (object value in assets)
                {
                    var asset = value as Dictionary<string, object>;
                    if (asset == null || !Equals(AssetName, Read(asset, "name")))
                        continue;
                    string url = Read(asset, "browser_download_url") as string;
                    long size;
                    if (url != RepositoryUrl + "/releases/download/" + tag + "/" + AssetName ||
                        !long.TryParse(Convert.ToString(Read(asset, "size"), CultureInfo.InvariantCulture), out size) || size <= 0 || size > MaxAssetSize)
                        continue;

                    latest = new Release { Version = version, Url = url, Digest = Read(asset, "digest") as string, Size = size };
                    break;
                }
            }
            return latest;
        }

        private static object Read(IDictionary<string, object> values, string key)
        {
            object value;
            return values.TryGetValue(key, out value) ? value : null;
        }

        private static async Task Download(HttpClient client, Release release, string destination)
        {
            using (var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(60)))
            using (var response = await client.GetAsync(release.Url, HttpCompletionOption.ResponseHeadersRead, timeout.Token))
            {
                response.EnsureSuccessStatusCode();
                using (var remote = await response.Content.ReadAsStreamAsync())
                using (var local = new FileStream(destination, FileMode.CreateNew, FileAccess.Write, FileShare.None, 81920, true))
                {
                    byte[] buffer = new byte[81920];
                    long size = 0;
                    int bytes;
                    while ((bytes = await remote.ReadAsync(buffer, 0, buffer.Length, timeout.Token)) != 0)
                    {
                        size += bytes;
                        if (size > release.Size)
                            throw new InvalidDataException("Kích thước tệp tải về không khớp với bản phát hành.");
                        await local.WriteAsync(buffer, 0, bytes, timeout.Token);
                    }
                    if (size != release.Size)
                        throw new InvalidDataException("Tệp cập nhật tải về chưa đầy đủ.");
                    local.Flush(true);
                }
            }

            if (!string.IsNullOrWhiteSpace(release.Digest))
            {
                string actual;
                using (var sha = SHA256.Create())
                using (var stream = File.OpenRead(destination))
                    actual = "sha256:" + BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
                if (!string.Equals(actual, release.Digest, StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException("Mã kiểm tra SHA-256 của tệp cập nhật không khớp.");
            }

            AssemblyName assembly = AssemblyName.GetAssemblyName(destination);
            if (assembly.Name != Path.GetFileNameWithoutExtension(AssetName) || assembly.Version.Major != release.Version.Major
                || assembly.Version.Minor != release.Version.Minor || assembly.Version.Build != release.Version.Build
                || assembly.ProcessorArchitecture != ProcessorArchitecture.Amd64)
                throw new InvalidDataException("Tệp tải về không phải bản cập nhật ScreenShotTool native tương thích.");
        }

        internal static Process PrepareHelper(string stage, string target, int processId)
        {
            File.WriteAllText(Path.Combine(stage, "target"), Path.GetFileName(target));
            string helper = Path.Combine(stage, "helper.exe");
            File.Copy(Application.ExecutablePath, helper);
            return Launch(helper, "--apply-update " + processId.ToString(CultureInfo.InvariantCulture));
        }

        internal static int Apply(string processId)
        {
            string stage = Path.GetDirectoryName(Application.ExecutablePath);
            int parentId;
            if (!IsStageName(Path.GetFileName(stage)) || Path.GetFileName(Application.ExecutablePath) != "helper.exe" ||
                !int.TryParse(processId, NumberStyles.None, CultureInfo.InvariantCulture, out parentId))
                return 1;

            string target = null;
            string backup = Path.Combine(stage, "backup.exe");
            Process replacementProcess = null;
            bool swapped = false;
            try
            {
                string fileName = File.ReadAllText(Path.Combine(stage, "target"));
                if (Path.GetFileName(fileName) != fileName || !string.Equals(Path.GetExtension(fileName), ".exe", StringComparison.OrdinalIgnoreCase))
                    return 1;
                target = Path.Combine(Path.GetDirectoryName(stage), fileName);
                File.WriteAllText(Path.Combine(stage, "helper-pid"), Process.GetCurrentProcess().Id.ToString(CultureInfo.InvariantCulture));
                using (Process parent = FindProcess(parentId))
                {
                    if (parent != null && !parent.WaitForExit(20000))
                        return 1;
                }
                File.Replace(Path.Combine(stage, "replacement.exe"), target, backup);
                swapped = true;
                replacementProcess = Launch(target, "--update-ready " + Path.GetFileName(stage));
                var elapsed = Stopwatch.StartNew();
                while (elapsed.Elapsed < TimeSpan.FromSeconds(30) && !replacementProcess.HasExited)
                {
                    if (File.Exists(Path.Combine(stage, "ready")))
                    {
                        File.Delete(backup);
                        return 0;
                    }
                    Thread.Sleep(100);
                }
                throw new TimeoutException("Bản cập nhật chưa mở được khay hệ thống.");
            }
            catch (Exception error)
            {
                try
                {
                    if (replacementProcess != null && !replacementProcess.HasExited)
                    {
                        replacementProcess.Kill();
                        if (!replacementProcess.WaitForExit(10000))
                            throw new TimeoutException("Bản cập nhật chưa thoát.");
                    }
                    if (swapped)
                        File.Replace(backup, target, null);
                    if (target != null && File.Exists(target))
                    {
                        File.WriteAllText(Path.Combine(stage, "update-failed"), error.Message);
                        using (Launch(target, "--update-ready " + Path.GetFileName(stage))) { }
                    }
                }
                catch (Exception recoveryError)
                {
                    try { File.WriteAllText(Path.Combine(stage, "update-failed"), error + "\n" + recoveryError); }
                    catch (IOException) { }
                }
                return 1;
            }
            finally { replacementProcess?.Dispose(); }
        }

        internal static void ConfirmReady(string directory, AppSettings settings)
        {
            string applicationFolder = Path.GetDirectoryName(Application.ExecutablePath);
            if (!IsStageName(directory))
                return;
            string stage = Path.Combine(applicationFolder, directory);
            if (!Directory.Exists(stage))
                return;
            try
            {
                int pid;
                if (!int.TryParse(File.ReadAllText(Path.Combine(stage, "helper-pid")), out pid))
                    return;
                File.WriteAllText(Path.Combine(stage, "ready"), "");
                string failure = Path.Combine(stage, "update-failed");
                if (File.Exists(failure))
                {
                    settings.Log("Đã khôi phục bản cũ. " + File.ReadAllText(failure));
                    MessageBox.Show("Bản cập nhật gặp lỗi. ScreenShotTool đã khôi phục bản trước đó.", Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                }
                ThreadPool.QueueUserWorkItem(delegate
                {
                    using (Process helper = FindProcess(pid))
                        if (helper != null && !helper.WaitForExit(30000))
                            return;
                    if (!File.Exists(Path.Combine(stage, "backup.exe")))
                        TryDelete(stage);
                });
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException) { settings.Log(error.Message); }
        }

        private static bool IsStageName(string name)
        {
            return name != null && Regex.IsMatch(name, @"^\.sst-native-update-[a-f0-9]{32}$");
        }

        private static Process FindProcess(int id)
        {
            try { return Process.GetProcessById(id); }
            catch (ArgumentException) { return null; }
        }

        private static Process Launch(string executable, string args)
        {
            return Process.Start(new ProcessStartInfo(executable, args)
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                WorkingDirectory = Path.GetDirectoryName(executable)
            });
        }

        private static void TryDelete(string directory)
        {
            try { Directory.Delete(directory, true); }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException) { }
        }

        internal static void OpenBrowser(string url, AppSettings settings)
        {
            try { Process.Start(new ProcessStartInfo(url) { UseShellExecute = true }); }
            catch (Exception error) { settings.Log(error.Message); }
        }

        private static void Inform(string message)
        {
            MessageBox.Show(message, Title, MessageBoxButtons.OK, MessageBoxIcon.Information);
        }
    }
}
