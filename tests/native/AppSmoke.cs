using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace ScreenShotToolNative
{
    internal static class AppSmoke
    {
        [STAThread]
        private static int Main(string[] arguments)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            string directory = Path.Combine(Path.GetTempPath(), "sst-app-smoke-" + Guid.NewGuid().ToString("N"));
            string previousAppData = Environment.GetEnvironmentVariable("APPDATA");
            try
            {
                Environment.SetEnvironmentVariable("APPDATA", directory);
                if (arguments.Length == 2 && arguments[0] == "--live-startup")
                {
                    VerifyLiveStartup(directory, Path.GetFullPath(arguments[1]));
                    return 0;
                }
                Require(arguments.Length == 0, "Expected --live-startup <native EXE> or no arguments.");
                VerifySettingsAndHistory(directory);
                VerifyColorPicker();
                VerifyIconSet();
                VerifyShortcutFields();
                VerifyCompatibleRelease();
                VerifyStartupRegistration(directory);
                Console.WriteLine("Native app settings, history tray, startup registration, and update selection passed.");
                return 0;
            }
            finally
            {
                Environment.SetEnvironmentVariable("APPDATA", previousAppData);
                var timer = Stopwatch.StartNew();
                while (Directory.Exists(directory))
                {
                    try { Directory.Delete(directory, true); }
                    catch (IOException) when (timer.ElapsedMilliseconds < 3000) { Thread.Sleep(50); }
                    catch (UnauthorizedAccessException) when (timer.ElapsedMilliseconds < 3000) { Thread.Sleep(50); }
                }
            }
        }

        private static void VerifySettingsAndHistory(string appData)
        {
            string folder = Path.Combine(appData, "ScreenShotTool");
            Directory.CreateDirectory(folder);
            string config = Path.Combine(folder, AppSettings.ConfigName);
            File.WriteAllText(config,
                "{\"color\":\"#123\",\"width\":\"bad\",\"theme\":\"dark\",\"capture_hotkey\":\"Ctrl+Shift+Alt+F11\",\"editor_hotkeys\":{\"undo\":\"Ctrl+U\"},\"unknown\":9}",
                new UTF8Encoding(true));
            var settings = new AppSettings();
            Require(settings.DrawColor.ToArgb() == Color.FromArgb(17, 34, 51).ToArgb(), "Short RGB color migration.");
            Require(settings.DrawWidth == 4 && settings.DarkTheme, "Independent setting validation.");
            Require(settings.EditorHotkeys["undo"] == "Ctrl+U", "Configurable editor hotkey migration.");
            Require(settings.CaptureHotkey == "Ctrl+Alt+Shift+F11", "Canonical hotkey comparison.");
            bool changed = false;
            settings.Changed += () => changed = true;
            settings.DrawWidth = 9;
            settings.Save();
            Require(changed && new AppSettings().DrawWidth == 9, "Atomic settings save and redraw notification.");
            Require(File.ReadAllText(config).Contains("\"unknown\":9"), "Unknown config key preservation.");

            using (var tray = new TrayContext(settings))
            {
                var menu = (ContextMenuStrip)typeof(TrayContext).GetField("menu", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(tray);
                var historyMenu = (ToolStripMenuItem)typeof(TrayContext).GetField("historyItem", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(tray);
                OpenHistoryMenu(menu, historyMenu);
                Require(historyMenu.DropDownItems.Count == 1 && !historyMenu.DropDownItems[0].Enabled, "Empty history submenu placeholder.");
                menu.Close();

                var history = new CaptureHistory(settings);
                byte[] png;
                using (var sample = new Bitmap(24, 12))
                    png = CaptureNative.EncodePng(sample);
                for (int i = 0; i < 22; i++)
                    history.Save(png);
                Require(history.Entries().Length == 20, "History retention.");
                OpenHistoryMenu(menu, historyMenu);
                Require(historyMenu.DropDownItems.OfType<ToolStripMenuItem>().Count() == 9, "Eight recent images and the clear command.");
                ((ToolStripMenuItem)historyMenu.DropDownItems[9]).PerformClick();
                Require(history.Entries().Length == 0, "Clearing history from the tray.");
                menu.Close();
                VerifyMaximizedEditor(tray, settings, folder, png);
            }
        }

        private static void VerifyMaximizedEditor(TrayContext tray, AppSettings settings, string folder, byte[] png)
        {
            void CheckWindow(string source)
            {
                Application.DoEvents();
                using (var editor = Application.OpenForms.OfType<EditorForm>().Single())
                    Require(editor.WindowState == FormWindowState.Maximized, source + " did not open a maximized editor.");
            }

            string path = Path.Combine(folder, "sample.png");
            File.WriteAllBytes(path, png);
            tray.OpenImage(path);
            CheckWindow("Opening a file");

            var openEditor = (Action<Bitmap>)typeof(TrayContext)
                .GetMethod("OpenEditor", BindingFlags.Instance | BindingFlags.NonPublic)
                .CreateDelegate(typeof(Action<Bitmap>), tray);
            using (var toast = new CaptureToast(new Bitmap(24, 12), settings.DarkTheme, true, png.Length, openEditor))
            {
                toast.Present();
                toast.AcceptButton.PerformClick();
            }
            CheckWindow("Opening a capture from the toast");
        }

        private static void VerifyColorPicker()
        {
            foreach (string theme in new[] { "light", "dark" })
            {
                var settings = new AppSettings { Theme = theme, DrawColor = Color.Orange };
                using (var dialog = new DesktopColorDialog(settings))
                {
                    var grid = dialog.Controls.OfType<TableLayoutPanel>().Single();
                    var hex = grid.Controls.OfType<TextBox>().Single();
                    var sliders = grid.Controls.OfType<NumericUpDown>().ToArray();
                    var hue = grid.Controls.OfType<TrackBar>().Single();
                    var confirm = (Button)dialog.AcceptButton;
                    Require(hex.Text == "#FFA500", "The custom color dialog did not load the active color.");
                    hex.Text = "#BAD";
                    Require(!confirm.Enabled && dialog.Color.ToArgb() == Color.Orange.ToArgb(),
                        "The color dialog accepted incomplete hex.");
                    hex.Text = "#FF0000";
                    hue.Value = 120;
                    Require(hex.Text == "#00FF00" && sliders[1].Value == 255,
                        "Changing the hue did not synchronize the new color and RGB.");
                    sliders[0].Value = 32;
                    Require(hex.Text == "#20FF00" && dialog.Color.ToArgb() == Color.FromArgb(32, 255, 0).ToArgb(),
                        "The RGB controls did not synchronize the preview.");
                    Require(settings.DrawColor.ToArgb() == Color.Orange.ToArgb(),
                        "Previewing a color changed the saved settings while the dialog was open.");
                }
            }
        }

        private static void VerifyShortcutFields()
        {
            var settings = new AppSettings { Theme = "dark", CaptureHotkey = "Ctrl+Alt+F11" };
            using (var dialog = new HotkeyDialog(settings) { Opacity = 0 })
            {
                dialog.Show();
                var fields = dialog.Controls.OfType<TableLayoutPanel>().Single().Controls.OfType<DesktopField>().ToArray();
                Require(fields.Length == 5 && fields.All(field => field.Input.BorderStyle == BorderStyle.None &&
                    field.Left == fields[0].Left && field.Width == fields[0].Width),
                    "Shortcut fields did not keep their unified alignment and style.");
                var capture = fields[0].Input;
                var save = (Button)dialog.AcceptButton;
                var onKeyDown = typeof(TextBox).GetMethod("OnKeyDown", BindingFlags.Instance | BindingFlags.NonPublic);
                onKeyDown.Invoke(capture, new object[] { new KeyEventArgs(Keys.Control | Keys.Alt | Keys.F10) });
                Require(capture.Text == "Ctrl+Alt+F10" && save.Enabled, "The styled field did not record the shortcut.");
                fields[1].Input.Text = capture.Text;
                Require(!save.Enabled, "Duplicate shortcuts could be saved.");
                fields[1].Input.Text = "Ctrl+Z";
                save.PerformClick();
                Require(dialog.DialogResult == DialogResult.OK && settings.CaptureHotkey == "Ctrl+Alt+F10",
                    "The recorded shortcut was not saved.");
            }
        }

        private static void VerifyIconSet()
        {
            foreach (DesktopIcon glyph in Enum.GetValues(typeof(DesktopIcon)))
            {
                if (glyph == DesktopIcon.None)
                    continue;
                foreach (int size in new[] { 16, 20, 24 })
                {
                    using (var frame = new Bitmap(size, size))
                    {
                        using (var graphics = Graphics.FromImage(frame))
                            DesktopIcons.Draw(graphics, glyph, new Rectangle(Point.Empty, frame.Size), Color.Orange, size);
                        int ink = 0;
                        for (int y = 0; y < size; y++)
                            for (int x = 0; x < size; x++)
                                if (frame.GetPixel(x, y).A > 100)
                                    ink++;
                        Require(ink >= 8 && frame.GetPixel(0, 0).A == 0 && frame.GetPixel(size - 1, size - 1).A == 0,
                            "Missing or clipped desktop icon: " + glyph + " at " + size + " px.");
                    }
                }
            }
            using (var small = DesktopIcons.SmallAppIcon.ToBitmap())
            {
                Color center = small.GetPixel(small.Width / 2, small.Height / 2);
                Require(center.A > 0 && center.R > center.B && small.GetPixel(0, 0).A == 0,
                    "The system tray did not load the warm, transparent application icon from the executable.");
            }
        }

        private static void OpenHistoryMenu(ContextMenuStrip menu, ToolStripMenuItem history)
        {
            menu.Show(new Point(-30000, -30000));
            history.ShowDropDown();
            Require(history.DropDown.Visible, "History submenu opens from the real tray context menu.");
        }

        private static void VerifyCompatibleRelease()
        {
            string legacy = ReleaseJson("v12.0.0", "ScreenShotTool.exe");
            string preview = ReleaseJson("v11.0.0", "ScreenShotTool-native.exe", true);
            string compatible = ReleaseJson("v10.0.0", "ScreenShotTool-native.exe");
            string older = ReleaseJson("v9.0.0", "ScreenShotTool-native.exe");
            Require(NativeUpdater.SelectRelease("[" + legacy + "]") == null, "Legacy updater asset exclusion.");
            var selected = NativeUpdater.SelectRelease(string.Join(",", new[] { "[" + legacy, preview, older, compatible + "]" }));
            Require(selected != null && selected.Version == new Version(10, 0, 0) && selected.Size == 1234,
                "The latest compatible stable native release is selected.");
        }

        private static void VerifyStartupRegistration(string directory)
        {
            string scratch = @"Software\ScreenShotTool-StartupSmoke-" + Guid.NewGuid().ToString("N");
            try
            {
                using (var root = Registry.CurrentUser.CreateSubKey(scratch))
                {
                    var settings = new AppSettings();
                    byte[] windowsDisabled = { 3, 0, 0, 0, 0x7f, 0xc3, 0x49, 0x03, 0xaf, 0x9e, 0xdd, 1 };
                    string name = StartupRegistration.EntryName;
                    var originalPath = Path.Combine(directory, "Bản Portable & thử", "ScreenShotTool-native.exe");
                    var renamedPath = Path.Combine(directory, "Bản mới", "Công cụ chụp màn hình.exe");
                    var original = new StartupRegistration(root, originalPath);
                    var relocated = new StartupRegistration(root, renamedPath);
                    using (var tray = new TrayContext(settings, original))
                    {
                        var item = StartupMenu(tray);
                        Require(item.CheckState == CheckState.Unchecked, "Initial startup status.");
                        item.PerformClick();
                        Require(item.CheckState == CheckState.Checked, "Tray enables startup and shows checked status.");
                        using (var run = root.OpenSubKey(StartupRegistration.RunKey))
                            Require(Equals(ReadRaw(run), '"' + originalPath + '"') && run.GetValueKind(name) == RegistryValueKind.String,
                                "An exact quoted REG_SZ command is persisted for the current executable.");
                        Require(relocated.Read() == StartupState.Unregistered, "A different executable path is not reported as enabled.");
                        using (var approval = root.CreateSubKey(StartupRegistration.ApprovalKey))
                            approval.SetValue(name, windowsDisabled, RegistryValueKind.Binary);
                        Require(StartupMenu(tray).CheckState == CheckState.Indeterminate, "An OS-disabled registration shows indeterminate in the tray.");
                    }
                    using (var tray = new TrayContext(settings, relocated))
                    {
                        var item = StartupMenu(tray);
                        item.PerformClick();
                        Require(item.CheckState == CheckState.Indeterminate && original.Read() == StartupState.Unregistered,
                            "The renamed copy claims the startup path while retaining the OS disabled state.");
                        using (var run = root.OpenSubKey(StartupRegistration.RunKey))
                            Require(Equals(ReadRaw(run), '"' + renamedPath + '"'), "The renamed path is quoted exactly.");
                        item.PerformClick();
                        using (var run = root.OpenSubKey(StartupRegistration.RunKey))
                            Require(item.CheckState == CheckState.Unchecked && ReadRaw(run) == null, "Tray disables startup by removing its Run entry.");
                        using (var approval = root.OpenSubKey(StartupRegistration.ApprovalKey))
                            Require(windowsDisabled.SequenceEqual((byte[])ReadRaw(approval)), "The Windows approval bytes remain intact.");
                    }
                    var tooLong = new StartupRegistration(root, Path.Combine(directory, new string('x', 260) + ".exe"));
                    bool rejected = false;
                    try { tooLong.Toggle(); }
                    catch (NotSupportedException) { rejected = true; }
                    Require(rejected && tooLong.Read() == StartupState.Unregistered, "An unsupported Run command length is rejected.");
                }
            }
            finally { Registry.CurrentUser.DeleteSubKeyTree(scratch, false); }
        }

        private static void VerifyLiveStartup(string directory, string nativeBinary)
        {
            string installation = Path.Combine(directory, "Cài đặt & startup test");
            Directory.CreateDirectory(installation);
            string installedExecutable = Path.Combine(installation, "Công cụ chụp màn hình.exe");
            File.Copy(nativeBinary, installedExecutable);
            byte[] approvalBefore = ReadStartupApproval();
            WriteStartupTestConfig(directory, "Ctrl+Alt+Shift+F11");
            using (var run = Registry.CurrentUser.OpenSubKey(StartupRegistration.RunKey, true))
            {
                Require(run != null, "The live Windows Run key must already exist.");
                object before = ReadRaw(run);
                Require(before == null || before is string, "The live registration has an unexpected type.");
                var kind = before == null ? RegistryValueKind.None : run.GetValueKind(StartupRegistration.EntryName);
                var startup = new StartupRegistration(Registry.CurrentUser, installedExecutable);
                using (var tray = new TrayContext(new AppSettings(), startup))
                {
                    var item = StartupMenu(tray);
                    bool attemptedRemoval = false;
                    try
                    {
                        Require(item.CheckState == CheckState.Unchecked && Equals(ReadRaw(run), before), "The live Run value was changed before the test.");
                        item.PerformClick();
                        Require(item.CheckState != CheckState.Unchecked && Equals(ReadRaw(run), '"' + installedExecutable + '"')
                            && run.GetValueKind(StartupRegistration.EntryName) == RegistryValueKind.String, "The tray wrote the real HKCU Run entry exactly.");
                        Console.WriteLine("The tray wrote the exact quoted REG_SZ command in Windows HKCU Run.");
                        LaunchRegisteredCommand(directory, (string)ReadRaw(run));
                        Require(Equals(ReadRaw(run), startup.Command), "A different program changed the live Run entry during validation.");
                        attemptedRemoval = true;
                        item.PerformClick();
                        Require(item.CheckState == CheckState.Unchecked && ReadRaw(run) == null,
                            "The tray removed the live HKCU Run entry.");
                        Console.WriteLine("The tray removed the Windows Run entry.");
                    }
                    finally
                    {
                        object current = ReadRaw(run);
                        if (!Equals(current, before))
                        {
                            Require(Equals(current, startup.Command) || (attemptedRemoval && current == null),
                                "Another program changed the Run entry; its value was preserved.");
                            if (before == null)
                                run.DeleteValue(StartupRegistration.EntryName, false);
                            else
                                run.SetValue(StartupRegistration.EntryName, before, kind);
                        }
                    }
                }
                Require(Equals(ReadRaw(run), before) && (before == null || kind == run.GetValueKind(StartupRegistration.EntryName)),
                    "The original Windows Run value and kind are restored.");
            }
            Require(approvalBefore.SequenceEqual(ReadStartupApproval()), "The existing Windows Startup approval was left unchanged.");
            Console.WriteLine("The original registration and Windows approval were preserved.");
        }

        private static ToolStripMenuItem StartupMenu(TrayContext tray)
        {
            const BindingFlags fields = BindingFlags.Instance | BindingFlags.NonPublic;
            var menu = (ContextMenuStrip)typeof(TrayContext).GetField("menu", fields).GetValue(tray);
            menu.Show(new Point(-30000, -30000));
            return (ToolStripMenuItem)typeof(TrayContext).GetField("startupItem", fields).GetValue(tray);
        }

        private static object ReadRaw(RegistryKey key)
        {
            return key?.GetValue(StartupRegistration.EntryName, null, RegistryValueOptions.DoNotExpandEnvironmentNames);
        }

        private static byte[] ReadStartupApproval()
        {
            using (var approval = Registry.CurrentUser.OpenSubKey(StartupRegistration.ApprovalKey))
                return ReadRaw(approval) as byte[] ?? Array.Empty<byte>();
        }

        private static void WriteStartupTestConfig(string directory, string hotkey)
        {
            string config = Path.Combine(directory, "ScreenShotTool");
            Directory.CreateDirectory(config);
            File.WriteAllText(Path.Combine(config, AppSettings.ConfigName), "{\"capture_hotkey\":\"" + hotkey + "\"}");
        }

        private static void LaunchRegisteredCommand(string directory, string command)
        {
            string executable = command.Trim('"');
            string installation = Path.GetDirectoryName(executable);
            string marker = Path.Combine(installation, ".sst-update-startupsmoke");
            Directory.CreateDirectory(marker);
            string childAppData = Path.Combine(directory, "second-appdata");
            WriteStartupTestConfig(childAppData, "Ctrl+Alt+Shift+F10");
            var start = new ProcessStartInfo(executable)
            {
                UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = installation
            };
            start.EnvironmentVariables["APPDATA"] = childAppData;
            start.EnvironmentVariables["SCREENSHOTTOOL_UPDATE_ID"] = Path.GetFileName(marker);
            using (var process = Process.Start(start))
            {
                try
                {
                    var elapsed = Stopwatch.StartNew();
                    string ready = Path.Combine(marker, "ready");
                    while (!File.Exists(ready) && !process.HasExited && elapsed.ElapsedMilliseconds < 10000)
                        Thread.Sleep(20);
                    Require(File.Exists(ready) && !process.HasExited, "The EXE from the quoted startup command reached the tray.");
                    Console.WriteLine("A manual launch of the registered EXE reached the tray.");
                }
                finally
                {
                    if (!process.HasExited)
                        process.Kill();
                    process.WaitForExit(3000);
                }
            }
        }

        private static string ReleaseJson(string tag, string name, bool prerelease = false)
        {
            return "{\"tag_name\":\"" + tag + "\",\"prerelease\":" + (prerelease ? "true" : "false")
                + ",\"assets\":[{\"name\":\"" + name + "\",\"size\":1234,\"browser_download_url\":\""
                + NativeUpdater.RepositoryUrl + "/releases/download/" + tag + "/" + name + "\"}]}";
        }

        private static void Require(bool condition, string message)
        {
            if (!condition)
                throw new InvalidOperationException(message);
        }
    }
}
