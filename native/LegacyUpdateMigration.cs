using System;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text.RegularExpressions;

namespace ScreenShotToolNative
{
    internal sealed class LegacyUpdateMigration
    {
        private const string Variable = "SCREENSHOTTOOL_UPDATE_ID";
        private const string StagePrefix = ".sst-update-";
        private const string History = "history";

        private readonly string stage;
        private readonly string recoveryFolder;

        private LegacyUpdateMigration(string stage, string recoveryFolder)
        {
            this.stage = stage;
            this.recoveryFolder = recoveryFolder;
        }

        internal static LegacyUpdateMigration Prepare(string installFolder)
        {
            string name = Environment.GetEnvironmentVariable(Variable);
            if (name == null)
                return null;
            Environment.SetEnvironmentVariable(Variable, null);
            if (!Regex.IsMatch(name, @"\A\.sst-update-[a-z0-9_]+\z"))
                return null;

            string stage = Path.Combine(installFolder, name);
            if (!IsDirectory(stage))
                return null;

            // The frozen Python app resolves its portable data relative to __file__, inside _internal.
            // Its installer moved that directory into previous and will remove it at readiness.
            string source = Path.Combine(stage, "previous", "_internal");
            string sourceConfig = Path.Combine(source, AppSettings.ConfigName);
            string sourceHistory = Path.Combine(source, History);
            bool hasConfig = IsFile(sourceConfig);
            string[] captures = IsDirectory(sourceHistory)
                ? Directory.GetFiles(sourceHistory, "*.png").Where(file =>
                    string.Equals(Path.GetExtension(file), ".png", StringComparison.OrdinalIgnoreCase)).ToArray()
                : Array.Empty<string>();
            if (!hasConfig && captures.Length == 0)
                return new LegacyUpdateMigration(stage, null);

            string config = Path.Combine(installFolder, AppSettings.ConfigName);
            string history = Path.Combine(installFolder, History);
            bool useInstallFolder = hasConfig && CanPreserveAt(sourceConfig, config) &&
                CanPreserveHistory(captures, history);
            string recovery = useInstallFolder ? null : Path.Combine(installFolder,
                "ScreenShotTool-legacy-data-" + name.Substring(StagePrefix.Length));
            string destination = recovery ?? installFolder;
            foreach (string capture in captures)
                PreserveFile(capture, Path.Combine(destination, History, Path.GetFileName(capture)));
            // Publish the portable configuration only after all the associated images are safe.
            if (hasConfig)
                PreserveFile(sourceConfig, Path.Combine(destination, AppSettings.ConfigName));

            return new LegacyUpdateMigration(stage, recovery);
        }

        internal bool ConfirmReady(AppSettings settings)
        {
            if (recoveryFolder != null)
                settings.Log("Đã giữ dữ liệu bản cũ tại " + recoveryFolder);

            string ready = Path.Combine(stage, "ready");
            try
            {
                // Replacement, rollback, and deletion of this directory belong to the frozen installer.
                using (new FileStream(ready, FileMode.CreateNew, FileAccess.Write, FileShare.Delete)) { }
                return true;
            }
            catch (IOException error)
            {
                if (File.Exists(ready) || !Directory.Exists(stage))
                    return true;
                settings.Log("Không thể xác nhận cập nhật từ bản cũ. " + error.Message);
            }
            catch (UnauthorizedAccessException error)
            {
                settings.Log("Không thể xác nhận cập nhật từ bản cũ. " + error.Message);
            }
            return false;
        }

        private static bool CanPreserveHistory(string[] captures, string destination)
        {
            if (captures.Length == 0)
                return true;
            var attributes = EntryAttributes(destination);
            if (attributes == null)
                return true;
            return (attributes.Value & (FileAttributes.Directory | FileAttributes.ReparsePoint)) == FileAttributes.Directory &&
                captures.All(file => CanPreserveAt(file, Path.Combine(destination, Path.GetFileName(file))));
        }

        private static bool CanPreserveAt(string source, string destination)
        {
            var attributes = EntryAttributes(destination);
            if (attributes == null)
                return true;
            return (attributes.Value & (FileAttributes.Directory | FileAttributes.ReparsePoint)) == 0 &&
                FilesMatch(source, destination);
        }

        private static bool FilesMatch(string source, string destination)
        {
            using (var first = File.OpenRead(source))
            using (var second = File.OpenRead(destination))
            using (var hash = SHA256.Create())
                return first.Length == second.Length && hash.ComputeHash(first).SequenceEqual(hash.ComputeHash(second));
        }

        private static void PreserveFile(string source, string destination)
        {
            if (EntryAttributes(destination) != null)
            {
                if (CanPreserveAt(source, destination))
                    return;
                throw new IOException("Tệp dữ liệu đã tồn tại: " + destination);
            }

            Directory.CreateDirectory(Path.GetDirectoryName(destination));
            string temporary = destination + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                File.Copy(source, temporary);
                File.Move(temporary, destination);
            }
            finally
            {
                try { File.Delete(temporary); }
                catch (Exception error) when (error is IOException || error is UnauthorizedAccessException) { }
            }
        }

        private static bool IsFile(string path)
        {
            var attributes = EntryAttributes(path);
            return attributes.HasValue && (attributes.Value & FileAttributes.Directory) == 0;
        }

        private static bool IsDirectory(string path)
        {
            var attributes = EntryAttributes(path);
            return attributes.HasValue && (attributes.Value & FileAttributes.Directory) != 0;
        }

        private static FileAttributes? EntryAttributes(string path)
        {
            try { return File.GetAttributes(path); }
            catch (FileNotFoundException) { return null; }
            catch (DirectoryNotFoundException) { return null; }
        }
    }
}
