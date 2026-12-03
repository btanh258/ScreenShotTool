using System;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("ScreenShotTool")]
[assembly: AssemblyDescription("ScreenShotTool native Windows build")]
[assembly: AssemblyProduct("ScreenShotTool")]
[assembly: AssemblyVersion(ScreenShotToolNative.Program.VersionText)]
[assembly: AssemblyFileVersion(ScreenShotToolNative.Program.VersionText)]
[assembly: TargetFramework(".NETFramework,Version=v4.8", FrameworkDisplayName = ".NET Framework 4.8")]

namespace ScreenShotToolNative
{
    internal static class Program
    {
        internal const string VersionText = BuildVersion.Value;

        [STAThread]
        private static int Main(string[] args)
        {
            if (args.Length == 2 && args[0] == "--apply-update")
                return NativeUpdater.Apply(args[1]);

            string updateDirectory = args.Length == 2 && args[0] == "--update-ready" ? args[1] : null;
            LegacyUpdateMigration legacy = null;
            try
            {
                if (updateDirectory == null)
                    legacy = LegacyUpdateMigration.Prepare(Path.GetDirectoryName(Application.ExecutablePath));
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                // Exit before readiness so the frozen installer can restore the previous app and its data.
                System.Diagnostics.Trace.TraceError("Legacy update could not preserve user data: {0}", error);
                return 1;
            }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            var settings = new AppSettings();
            settings.Log("ScreenShotTool native v" + VersionText + " đang khởi động.");
            Application.ThreadException += (sender, error) => settings.Log(error.Exception.ToString());
            int exitCode = 0;
            using (var tray = new TrayContext(settings))
            {
                string openPath = args.Length == 1 && File.Exists(args[0]) ? Path.GetFullPath(args[0]) : null;
                tray.OnFirstMessage(() =>
                {
                    if (legacy != null && !legacy.ConfirmReady(settings))
                    {
                        exitCode = 1;
                        tray.ExitThread();
                        return;
                    }
                    NativeUpdater.ConfirmReady(updateDirectory, settings);
                    if (openPath != null)
                        tray.OpenImage(openPath);
                });
                Application.Run(tray);
            }
            return exitCode;
        }
    }

    internal sealed class TrayContext : ApplicationContext
    {
        private readonly AppSettings settings;
        private readonly StartupRegistration startup;
        private readonly ContextMenuStrip menu;
        private readonly NotifyIcon tray;
        private readonly GlobalHotkey hotkey;
        private readonly Control dispatcher = new Control();
        private readonly CaptureHistory history;
        private readonly ToolStripMenuItem captureItem, startupItem, historyItem, updateItem;
        private readonly HashSet<string> warnedHotkeys = new HashSet<string>();
        private string configuredShortcut;
        private bool editingHotkeys;

        internal TrayContext(AppSettings settings, StartupRegistration startup = null)
        {
            this.settings = settings;
            this.startup = startup ?? new StartupRegistration(Registry.CurrentUser, Application.ExecutablePath);
            history = new CaptureHistory(settings);
            menu = new ContextMenuStrip { Font = DesktopStyle.Body, Padding = new Padding(4, 5, 4, 5) };
            captureItem = Add(menu.Items, "Chụp màn hình", () => QueueCapture(0), DesktopIcon.Capture);
            var delayed = Add(menu.Items, "Chụp sau", glyph: DesktopIcon.Timer);
            delayed.DropDown.Opened += (sender, args) => DesktopStyle.RoundMenu(delayed.DropDown);
            Add(delayed.DropDownItems, "Ngay lập tức", () => QueueCapture(0));
            foreach (int delay in new[] { 3, 5, 10 })
                Add(delayed.DropDownItems, delay + " giây", () => QueueCapture(delay));
            startupItem = Add(menu.Items, "Khởi động cùng Windows", ToggleStartup, DesktopIcon.Power);
            menu.Items.Add(new ToolStripSeparator());
            Add(menu.Items, "Mở ảnh…", SelectImage, DesktopIcon.Folder);
            historyItem = Add(menu.Items, "Ảnh gần đây", glyph: DesktopIcon.History);
            historyItem.DropDown.Opened += (sender, args) => DesktopStyle.RoundMenu(historyItem.DropDown);
            menu.Items.Add(new ToolStripSeparator());
            updateItem = Add(menu.Items, "Kiểm tra cập nhật", CheckForUpdates, DesktopIcon.Refresh);
            Add(menu.Items, "Giới thiệu (v" + Program.VersionText + ")", ShowAbout, DesktopIcon.Info);
            menu.Items.Add(new ToolStripSeparator());
            Add(menu.Items, "Thoát", ExitThread, DesktopIcon.Exit);
            menu.Opening += (sender, args) =>
            {
                RefreshStartup();
                PopulateHistory();
                ApplyMenuTheme(menu, new DesktopMenuRenderer(DesktopStyle.For(settings.DarkTheme)));
            };
            menu.Opened += (sender, args) => DesktopStyle.RoundMenu(menu);

            tray = new NotifyIcon { Text = "Công cụ Chụp màn hình", Icon = DesktopIcons.SmallAppIcon, ContextMenuStrip = menu, Visible = true };
            tray.MouseDoubleClick += (sender, args) => { if (args.Button == MouseButtons.Left) QueueCapture(0); };
            hotkey = new GlobalHotkey(() => QueueCapture(0));
            var dispatcherHandle = dispatcher.Handle;
            settings.Changed += RefreshSettings;
            settings.EditingHotkeys += UpdateGlobalHotkey;
            RefreshSettings();
        }

        private static ToolStripMenuItem Add(ToolStripItemCollection items, string label, Action action = null,
            DesktopIcon glyph = DesktopIcon.None)
        {
            var menuItem = new ToolStripMenuItem(label) { Padding = new Padding(4, 4, 10, 4), Tag = glyph };
            if (action != null)
                menuItem.Click += (sender, args) => action();
            items.Add(menuItem);
            return menuItem;
        }

        private static void ApplyMenuTheme(ToolStrip strip, ToolStripRenderer renderer)
        {
            strip.Renderer = renderer;
            foreach (var item in strip.Items.OfType<ToolStripMenuItem>())
                if (item.HasDropDownItems)
                    ApplyMenuTheme(item.DropDown, renderer);
        }

        internal void OnFirstMessage(Action callback)
        {
            dispatcher.BeginInvoke(callback);
        }

        private void RefreshSettings()
        {
            captureItem.ShortcutKeyDisplayString = settings.CaptureHotkey;
            if (editingHotkeys || configuredShortcut == settings.CaptureHotkey)
                return;
            configuredShortcut = settings.CaptureHotkey;
            Hotkey desired = Hotkey.Parse(configuredShortcut, true) ?? Hotkey.Parse(AppSettings.DefaultCaptureHotkey, true);
            if (hotkey.Register(desired))
                settings.Log("Đã đăng ký phím chụp màn hình " + desired.Text + ".");
            else if (warnedHotkeys.Add(desired.Text))
            {
                settings.Log("Không đăng ký được phím chụp màn hình " + desired.Text + ".");
                tray.ShowBalloonTip(4000, "ScreenShotTool", desired.Text + " đang được ứng dụng khác sử dụng. Bạn vẫn có thể chụp từ menu khay hoặc đổi phím tắt.", ToolTipIcon.Warning);
            }
        }

        private void UpdateGlobalHotkey(bool editing)
        {
            editingHotkeys = editing;
            if (editing)
            {
                hotkey.Suspend();
                configuredShortcut = null;
            }
            else
                RefreshSettings();
        }

        private void QueueCapture(int seconds)
        {
            dispatcher.BeginInvoke(new Action(() =>
            {
                if (!menu.Visible)
                    CaptureService.Start(seconds, settings, OnCaptured);
                else
                {
                    // Opening a capture from the keyboard while the tray menu is open should close it first.
                    menu.Close();
                    QueueCapture(seconds);
                }
            }));
        }

        private void OnCaptured(Bitmap image)
        {
            byte[] png = null;
            try { png = CaptureNative.EncodePng(image); }
            catch (ExternalException error) { settings.Log("Không mã hóa được ảnh đã chụp. " + error.Message); }
            if (png != null)
                history.Save(png);
            CaptureService.Notify(image, settings, OpenEditor, png);
        }

        private void OpenEditor(Bitmap image)
        {
            EditorForm editor = null;
            try
            {
                editor = new EditorForm(image, settings);
                editor.Show();
                editor.Activate();
            }
            catch (Exception error)
            {
                if (editor == null)
                    image.Dispose();
                else
                    editor.Dispose();
                settings.Log(error.ToString());
                DesktopMessage.Show(settings, "Không mở được trình chỉnh sửa", error.Message);
            }
        }

        private void SelectImage()
        {
            using (var dialog = new OpenFileDialog { Title = "Mở ảnh", Filter = EditorImageFiles.OpenFilter })
                if (dialog.ShowDialog() == DialogResult.OK)
                    OpenImage(dialog.FileName);
        }

        internal void OpenImage(string path)
        {
            try { OpenEditor(EditorImageFiles.Load(path)); }
            catch (Exception error)
            {
                settings.Log(error.ToString());
                DesktopMessage.Show(settings, "Không mở được ảnh", path + "\n\n" + error.Message);
            }
        }

        private void ShowAbout()
        {
            using (var dialog = new AboutDialog(settings) { StartPosition = FormStartPosition.CenterScreen })
                dialog.ShowDialog();
        }

        private void PopulateHistory()
        {
            foreach (ToolStripItem item in historyItem.DropDownItems.Cast<ToolStripItem>().ToArray())
                item.Dispose();
            var items = historyItem.DropDownItems;
            foreach (string path in history.Entries().Take(8))
                Add(items, Path.GetFileName(path), () => OpenImage(path));
            if (items.Count == 0)
                Add(items, "(chưa có ảnh nào)").Enabled = false;
            else
            {
                items.Add(new ToolStripSeparator());
                Add(items, "Xóa lịch sử ảnh", () => history.Clear());
            }
        }

        private void RefreshStartup()
        {
            try { ShowStartupState(startup.Read()); }
            catch (Exception error) when (error is System.Security.SecurityException || error is UnauthorizedAccessException || error is IOException)
            {
                settings.Log(error.ToString());
                ShowStartupState(StartupState.Unregistered);
            }
        }

        private void ShowStartupState(StartupState state)
        {
            startupItem.CheckState = state == StartupState.Enabled ? CheckState.Checked
                : state == StartupState.DisabledByWindows ? CheckState.Indeterminate : CheckState.Unchecked;
            startupItem.Text = state == StartupState.DisabledByWindows
                ? "Khởi động cùng Windows (đã tắt trong Cài đặt)" : "Khởi động cùng Windows";
        }

        private void ToggleStartup()
        {
            try
            {
                StartupState state = startup.Toggle();
                ShowStartupState(state);
                if (state == StartupState.DisabledByWindows)
                    tray.ShowBalloonTip(4000, "ScreenShotTool", "Mục khởi động đã được đăng ký. Bật ScreenShotTool trong Cài đặt → Ứng dụng → Khởi động.", ToolTipIcon.Info);
            }
            catch (Exception error) when (error is System.Security.SecurityException || error is UnauthorizedAccessException || error is IOException || error is NotSupportedException)
            {
                settings.Log(error.ToString());
                string message = error is NotSupportedException ? error.Message : "Không đổi được thiết lập khởi động cùng Windows.";
                tray.ShowBalloonTip(4000, "ScreenShotTool", message, ToolTipIcon.Warning);
            }
        }

        private async void CheckForUpdates()
        {
            updateItem.Enabled = false;
            try
            {
                if (await NativeUpdater.Check(settings))
                    ExitThread();
            }
            finally
            {
                if (!updateItem.IsDisposed)
                    updateItem.Enabled = true;
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                settings.Changed -= RefreshSettings;
                settings.EditingHotkeys -= UpdateGlobalHotkey;
                hotkey.Dispose();
                tray.Dispose();
                menu.Dispose();
                dispatcher.Dispose();
            }
            base.Dispose(disposing);
        }
    }

    internal sealed class GlobalHotkey : NativeWindow, IDisposable
    {
        private const int Id = 1;
        private readonly Action onPressed;
        private bool registered;

        internal GlobalHotkey(Action onPressed)
        {
            this.onPressed = onPressed;
            CreateHandle(new CreateParams { Caption = "ScreenShotTool Hotkey", Parent = new IntPtr(-3) });
        }

        internal bool Register(Hotkey hotkey)
        {
            Suspend();
            registered = RegisterHotKey(Handle, Id, hotkey.Modifiers | 0x4000, (int)hotkey.Key);
            return registered;
        }

        internal void Suspend()
        {
            if (!registered)
                return;
            UnregisterHotKey(Handle, Id);
            registered = false;
        }

        protected override void WndProc(ref Message message)
        {
            if (message.Msg == 0x0312 && message.WParam == new IntPtr(Id))
                onPressed();
            else
                base.WndProc(ref message);
        }

        public void Dispose()
        {
            Suspend();
            if (Handle != IntPtr.Zero)
                DestroyHandle();
        }

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool RegisterHotKey(IntPtr window, int id, int modifiers, int key);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool UnregisterHotKey(IntPtr window, int id);
    }

    internal sealed class CaptureHistory
    {
        private readonly AppSettings settings;
        private readonly string folder;

        internal CaptureHistory(AppSettings settings)
        {
            this.settings = settings;
            folder = Path.Combine(settings.DataDirectory, "history");
        }

        internal void Save(byte[] png)
        {
            string path = Path.Combine(folder, DateTime.Now.ToString("yyyyMMdd-HHmmss-fffffff", CultureInfo.InvariantCulture) + ".png");
            string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                Directory.CreateDirectory(folder);
                File.WriteAllBytes(temporary, png);
                if (File.Exists(path))
                    path = Path.Combine(folder, Path.GetFileNameWithoutExtension(path) + "-" + Guid.NewGuid().ToString("N") + ".png");
                File.Move(temporary, path);
                foreach (string stale in Entries().Skip(20))
                    Remove(stale);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                settings.Log("Không lưu được ảnh vào lịch sử. " + error.Message);
            }
            finally { Remove(temporary); }
        }

        internal string[] Entries()
        {
            try { return Directory.GetFiles(folder, "*.png").OrderByDescending(Path.GetFileName, StringComparer.Ordinal).ToArray(); }
            catch (DirectoryNotFoundException) { return Array.Empty<string>(); }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                settings.Log("Không đọc được lịch sử ảnh. " + error.Message);
                return Array.Empty<string>();
            }
        }

        internal void Clear()
        {
            foreach (string path in Entries())
                Remove(path);
        }

        private void Remove(string path)
        {
            try { File.Delete(path); }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                settings.Log("Không xóa được ảnh lịch sử. " + error.Message);
            }
        }
    }
}
