using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal class SettingsDialog : Form
    {
        private readonly bool dark;
        protected readonly TableLayoutPanel LayoutGrid;

        protected SettingsDialog(AppSettings settings, string title, int width = 475)
        {
            dark = settings.DarkTheme;
            Text = title;
            AutoScaleMode = AutoScaleMode.Dpi;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterParent;
            ShowInTaskbar = false;
            MinimizeBox = MaximizeBox = false;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            Padding = new Padding(18);
            BackColor = dark ? Color.FromArgb(28, 30, 37) : Color.FromArgb(246, 248, 252);
            ForeColor = dark ? Color.FromArgb(240, 242, 250) : Color.FromArgb(25, 32, 49);
            LayoutGrid = new TableLayoutPanel { AutoSize = true, Dock = DockStyle.Fill, ColumnCount = 2, MinimumSize = new Size(width, 1) };
            LayoutGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 57));
            LayoutGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 43));
            Controls.Add(LayoutGrid);
        }

        protected void AddHeading(string title)
        {
            var label = new Label { Text = title, AutoSize = true, Padding = new Padding(0, 11, 0, 3), ForeColor = dark ? Color.FromArgb(169, 193, 252) : Color.FromArgb(26, 77, 174) };
            AddWide(label);
        }

        protected void AddWide(Control control)
        {
            int row = LayoutGrid.RowCount++;
            LayoutGrid.Controls.Add(control, 0, row);
            LayoutGrid.SetColumnSpan(control, 2);
        }

        protected void AddRow(string caption, Control control)
        {
            int row = LayoutGrid.RowCount++;
            LayoutGrid.Controls.Add(new Label { Text = caption, Anchor = AnchorStyles.Left, AutoSize = true, Margin = new Padding(0, 4, 6, 4) }, 0, row);
            LayoutGrid.Controls.Add(control, 1, row);
        }

        protected void AddShortcut(string caption, string shortcut)
        {
            AddRow(caption, new Label { Text = shortcut, AutoSize = true, Anchor = AnchorStyles.Left, Margin = new Padding(3, 4, 3, 4) });
        }

        protected Button ActionButton(string label, Action action = null)
        {
            var button = new Button
            {
                Text = label, AutoSize = true, Height = 30, Padding = new Padding(8, 0, 8, 0),
                FlatStyle = FlatStyle.Flat, ForeColor = ForeColor,
                BackColor = dark ? Color.FromArgb(45, 49, 62) : Color.White
            };
            if (action != null)
                button.Click += (sender, args) => action();
            return button;
        }

        protected void AddFooter(params Button[] buttons)
        {
            var footer = new FlowLayoutPanel
            {
                AutoSize = true, Dock = DockStyle.Fill, WrapContents = false,
                FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(0, 12, 0, 0)
            };
            footer.Controls.AddRange(buttons);
            AddWide(footer);
        }

        protected TextBox KeyInput(string value)
        {
            return new TextBox
            {
                Text = value, Anchor = AnchorStyles.Left | AnchorStyles.Right,
                BorderStyle = BorderStyle.FixedSingle, ForeColor = ForeColor,
                BackColor = dark ? Color.FromArgb(45, 49, 62) : Color.White
            };
        }
    }

    internal sealed class HotkeyDialog : SettingsDialog
    {
        private static readonly string[] Captions = { "Chụp màn hình", "Hoàn tác", "Làm lại", "Xóa vùng chọn", "Sửa văn bản" };
        private static readonly string[] Actions = new[] { "capture_hotkey" }.Concat(AppSettings.EditorActions).ToArray();
        private readonly AppSettings settings;
        private readonly TextBox[] inputs = new TextBox[Actions.Length];
        private readonly Label feedback;
        private readonly Button save;

        internal HotkeyDialog(AppSettings settings) : base(settings, "Phím tắt")
        {
            this.settings = settings;
            AddWide(new Label { Text = "Bấm tổ hợp phím hoặc nhập trực tiếp vào ô.", AutoSize = true });
            AddHeading("Chụp màn hình");
            AddInput(0, settings.CaptureHotkey);
            AddHeading("Trình chỉnh sửa");
            for (int i = 1; i < Actions.Length; i++)
                AddInput(i, settings.EditorHotkeys[Actions[i]]);

            feedback = new Label { AutoSize = true, MinimumSize = new Size(430, 24), Padding = new Padding(0, 8, 0, 0) };
            AddWide(feedback);
            save = ActionButton("Lưu", Save);
            var cancel = ActionButton("Hủy");
            cancel.DialogResult = DialogResult.Cancel;
            CancelButton = cancel;
            AcceptButton = save;
            AddFooter(save, cancel, ActionButton("Khôi phục mặc định", Reset));
            foreach (var input in inputs)
                input.TextChanged += (sender, args) => ValidateInputs(null);
            ValidateInputs(null);
        }

        private void AddInput(int index, string value)
        {
            var input = KeyInput(value);
            input.AccessibleName = Captions[index];
            input.KeyDown += (sender, args) => RecordKey(index, input, args);
            AddRow(Captions[index], input);
            inputs[index] = input;
        }

        private static void RecordKey(int index, TextBox input, KeyEventArgs args)
        {
            int modifiers = (args.Control ? 2 : 0) | (args.Alt ? 1 : 0) | (args.Shift ? 4 : 0);
            if (GetKeyState(Keys.LWin) < 0 || GetKeyState(Keys.RWin) < 0)
                modifiers |= 8;
            if (modifiers == 2 && (args.KeyCode == Keys.V || args.KeyCode == Keys.X || args.KeyCode == Keys.C || args.KeyCode == Keys.A) && input.SelectionLength > 0)
                return;
            if (modifiers == 0 && (index < 3 || (args.KeyCode != Keys.Delete && (args.KeyCode < Keys.F1 || args.KeyCode > Keys.F12))))
                return;
            Hotkey key = Hotkey.FromKey(args.KeyCode, modifiers);
            if (key == null)
                return;
            input.Text = key.Text;
            input.SelectionStart = input.TextLength;
            args.SuppressKeyPress = true;
        }

        private void Reset()
        {
            inputs[0].Text = AppSettings.DefaultCaptureHotkey;
            for (int i = 1; i < Actions.Length; i++)
                inputs[i].Text = AppSettings.DefaultEditorHotkeys[i - 1];
        }

        private bool ValidateInputs(IDictionary<string, string> result)
        {
            var assigned = new Dictionary<string, string>();
            string message = "";
            for (int i = 0; i < Actions.Length; i++)
            {
                string text = inputs[i].Text;
                if (i == 4 && string.IsNullOrWhiteSpace(text))
                    text = AppSettings.DefaultEditorHotkeys[3];
                Hotkey key = Hotkey.Parse(text, i < 3, i == 4);
                if (key == null)
                {
                    message = "«" + Captions[i] + "» cần một tổ hợp hợp lệ.";
                    break;
                }
                string conflicting;
                if (assigned.TryGetValue(key.Text, out conflicting))
                {
                    message = "«" + Captions[i] + "» trùng phím với «" + conflicting + "».";
                    break;
                }
                assigned[key.Text] = Captions[i];
                if (result != null)
                    result[Actions[i]] = key.Text;
            }
            feedback.Text = message;
            save.Enabled = message.Length == 0;
            return save.Enabled;
        }

        private void Save()
        {
            var values = new Dictionary<string, string>();
            if (!ValidateInputs(values))
                return;
            settings.CaptureHotkey = values[Actions[0]];
            foreach (string action in AppSettings.EditorActions)
                settings.EditorHotkeys[action] = values[action];
            settings.Save();
            DialogResult = DialogResult.OK;
        }

        [DllImport("user32.dll")]
        private static extern short GetKeyState(Keys key);
    }

    internal sealed class AboutDialog : SettingsDialog
    {
        internal AboutDialog(AppSettings settings) : base(settings, "Giới thiệu · ScreenShotTool")
        {
            AddHeading("ScreenShotTool v" + Program.VersionText + " · Windows");
            AddShortcut("Mở lớp phủ chụp màn hình", settings.CaptureHotkey);
            AddShortcut("Chụp toàn bộ desktop", "Enter");
            AddShortcut("Chụp cửa sổ hoặc desktop", "Space");
            AddShortcut("Hủy chụp", "Esc");
            AddHeading("Trình chỉnh sửa");
            AddShortcut("Hoàn tác / Làm lại", settings.EditorHotkeys["undo"] + " / " + settings.EditorHotkeys["redo"]);
            AddShortcut("Chọn tất cả / Xóa vùng chọn", "Ctrl+A / " + settings.EditorHotkeys["delete"]);
            AddShortcut("Sửa văn bản", settings.EditorHotkeys["edit_text"]);
            AddShortcut("Mở / Lưu / Sao chép", "Ctrl+O / Ctrl+S / Ctrl+C");
            AddShortcut("Thu phóng vừa khung", "Ctrl+0");
            AddShortcut("Di chuyển 1 / 10 pixel", "Mũi tên / Shift+Mũi tên");
            AddShortcut("Xác nhận / Hủy cắt", "Enter / Esc");
            var close = ActionButton("Đóng");
            close.DialogResult = DialogResult.Cancel;
            CancelButton = close;
            AddFooter(close, ActionButton("Gán phím tắt…", () =>
            {
                settings.ShowEditorSettings(this);
                DialogResult = DialogResult.OK;
            }), ActionButton("GitHub", () => NativeUpdater.OpenBrowser(NativeUpdater.RepositoryUrl, settings)),
                ActionButton("Giấy phép WebP", ShowWebpLicense));
        }

        private void ShowWebpLicense()
        {
            using (var stream = typeof(Program).Assembly.GetManifestResourceStream("ScreenShotToolNative.EditorWebPLicense.txt"))
            using (var reader = new StreamReader(stream))
            using (var dialog = new Form { Text = "Giấy phép libwebp", StartPosition = FormStartPosition.CenterParent, Size = new Size(620, 500) })
            {
                dialog.Controls.Add(new TextBox
                {
                    Dock = DockStyle.Fill, Multiline = true, ReadOnly = true,
                    ScrollBars = ScrollBars.Vertical, Text = reader.ReadToEnd()
                });
                dialog.ShowDialog(this);
            }
        }
    }
}
