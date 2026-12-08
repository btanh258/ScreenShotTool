using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;

[assembly: AssemblyTitle("ScreenShotTool migration")]
[assembly: AssemblyProduct("ScreenShotTool")]
[assembly: AssemblyVersion(ScreenShotToolMigration.Build.Version)]
[assembly: AssemblyFileVersion(ScreenShotToolMigration.Build.Version)]

namespace ScreenShotToolMigration
{
    internal static class Bridge
    {
        private static readonly Encoding Utf8 = new UTF8Encoding(false);

        [STAThread]
        private static int Main(string[] args)
        {
            if (args.Length != 2 || args[0] != "--update-ready" ||
                !Regex.IsMatch(args[1], @"\A\.sst-native-update-[0-9a-f]{32}\z"))
            {
                MessageBox.Show("Để cài ScreenShotTool, hãy tải ScreenShotTool-rust.exe từ trang phát hành.",
                    "ScreenShotTool", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return 1;
            }

            var deadline = Stopwatch.StartNew();
            string target = Assembly.GetExecutingAssembly().Location;
            string stage = Path.Combine(Path.GetDirectoryName(target), args[1]);
            try
            {
                return Migrate(target, stage, args[1], deadline) ? 0 : 1;
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException ||
                error is InvalidOperationException || error is ArgumentException ||
                error is System.ComponentModel.Win32Exception || error is CryptographicException)
            {
                Trace.TraceError("ScreenShotTool migration: {0}", error);
                return 1;
            }
        }

        private static bool Migrate(string target, string stage, string stageName, Stopwatch deadline)
        {
            string backup = Path.Combine(stage, "backup.exe");
            if (!Ordinary(stage, true) || !Ordinary(backup, false) ||
                ReadSmall(Path.Combine(stage, "target")) != Path.GetFileName(target) ||
                !int.TryParse(ReadSmall(Path.Combine(stage, "helper-pid")), NumberStyles.None,
                    CultureInfo.InvariantCulture, out int helperId) || helperId <= 0)
                return false;

            using (Process legacy = Process.GetProcessById(helperId))
            {
                string helper = Path.Combine(stage, "helper.exe");
                if (!Ordinary(helper, false) ||
                    !string.Equals(legacy.MainModule.FileName, helper, StringComparison.OrdinalIgnoreCase))
                    return false;

                string replacement = Path.Combine(stage, "rust.exe");
                string installedBridge = Path.Combine(stage, "bridge.exe");
                if (File.Exists(installedBridge) || Directory.Exists(installedBridge))
                    return false;
                Extract(replacement);

                // The legacy helper keeps its original backup while the real Rust tray starts.
                // Windows allows the running bridge to be retained under a new name during ReplaceFile.
                if (legacy.HasExited || deadline.ElapsedMilliseconds >= 18000)
                    return false;
                File.Replace(replacement, target, installedBridge);

                using (Process child = Process.Start(new ProcessStartInfo(target, "--native-bridge-ready " + stageName)
                {
                    UseShellExecute = false,
                    CreateNoWindow = true,
                    WorkingDirectory = Path.GetDirectoryName(target),
                }))
                {
                    bool committed = false;
                    try
                    {
                        string ready = Path.Combine(stage, "rust-ready");
                        string pid = child.Id.ToString(CultureInfo.InvariantCulture);
                        while (deadline.ElapsedMilliseconds < 18000 && !legacy.HasExited && !child.HasExited)
                        {
                            if (ReadSmall(ready) == pid)
                            {
                                CreateMarker(Path.Combine(stage, "ready"), "");
                                committed = legacy.WaitForExit(5000) && !File.Exists(backup) &&
                                    !File.Exists(Path.Combine(stage, "update-failed"));
                                return committed;
                            }
                            Thread.Sleep(60);
                        }
                        return false;
                    }
                    finally
                    {
                        if (!committed && !child.HasExited)
                        {
                            child.Kill();
                            child.WaitForExit(4000);
                        }
                    }
                }
            }
        }

        private static void Extract(string target)
        {
            using (Stream payload = Assembly.GetExecutingAssembly().GetManifestResourceStream("ScreenShotTool-rust.exe"))
            using (var output = new FileStream(target, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None))
            using (var sha256 = SHA256.Create())
            {
                payload.CopyTo(output);
                output.Flush(true);
                output.Position = 0;
                string digest = BitConverter.ToString(sha256.ComputeHash(output)).Replace("-", "");
                if (digest != Build.Sha256)
                    throw new InvalidDataException("The embedded ScreenShotTool executable failed SHA-256 validation.");
            }
        }

        private static bool Ordinary(string path, bool directory)
        {
            if (!(directory ? Directory.Exists(path) : File.Exists(path)))
                return false;
            return (File.GetAttributes(path) & FileAttributes.ReparsePoint) == 0;
        }

        private static string ReadSmall(string filename)
        {
            if (!Ordinary(filename, false))
                return null;
            using (var stream = new FileStream(filename, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
            {
                if (stream.Length > 1024)
                    return null;
                using (var reader = new StreamReader(stream, Utf8, true))
                    return reader.ReadToEnd();
            }
        }

        private static void CreateMarker(string path, string value)
        {
            using (var file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.Read))
            {
                byte[] bytes = Utf8.GetBytes(value);
                file.Write(bytes, 0, bytes.Length);
                file.Flush(true);
            }
        }
    }
}
