using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal class SettingsDialog : Form
    {
        protected readonly DesktopStyle Theme;
        protected readonly TableLayoutPanel LayoutGrid;

        protected SettingsDialog(AppSettings settings, string title, int width = 475)
            : this(DesktopStyle.For(settings?.DarkTheme ?? false), title, width)
        {
        }

        protected SettingsDialog(DesktopStyle theme, string title, int width)
        {
            Theme = theme;
            Text = title;
            Icon = DesktopIcons.AppIcon;
            AutoScaleMode = AutoScaleMode.Dpi;
            AutoScaleDimensions = new SizeF(96, 96);
            Font = DesktopStyle.Body;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterParent;
            ShowInTaskbar = false;
            MinimizeBox = MaximizeBox = false;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            Padding = new Padding(22);
            BackColor = Theme.Window;
            ForeColor = Theme.Text;
            LayoutGrid = new TableLayoutPanel { AutoSize = true, Dock = DockStyle.Fill, ColumnCount = 2, MinimumSize = new Size(width, 1) };
            LayoutGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 57));
            LayoutGrid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 43));
            Controls.Add(LayoutGrid);
        }

        protected void AddHeading(string title)
        {
            var label = new Label { Text = title, AutoSize = true, Padding = new Padding(0, 11, 0, 4),
                ForeColor = Theme.Accent, Font = DesktopStyle.Heading };
            AddWide(label);
        }

        protected void AddTitle(string title)
        {
            AddWide(new Label { Text = title, Font = DesktopStyle.DialogTitle, ForeColor = Theme.Text,
                AutoSize = true, Margin = new Padding(0, 0, 0, 6) });
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            Theme.ApplyCaption(this);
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
            LayoutGrid.Controls.Add(new Label { Text = caption, Anchor = AnchorStyles.Left, AutoSize = true,
                Margin = new Padding(0, 6, 8, 6) }, 0, row);
            LayoutGrid.Controls.Add(control, 1, row);
        }

        protected void AddShortcut(string caption, string shortcut)
        {
            AddRow(caption, new Label { Text = shortcut, AutoSize = true, Anchor = AnchorStyles.Left,
                Padding = new Padding(7, 3, 7, 3), BackColor = Theme.Panel, ForeColor = Theme.Text,
                Margin = new Padding(0, 3, 0, 3) });
        }

        protected Button ActionButton(string label, Action action = null, bool primary = false, DesktopIcon glyph = DesktopIcon.None)
        {
            var button = new DesktopButton
            {
                Text = label, AutoSize = true, MinimumSize = new Size(76, 34),
                Padding = new Padding(glyph == DesktopIcon.None ? 9 : 30, 0, 9, 0),
                Margin = new Padding(4, 0, 0, 0), Glyph = glyph
            };
            button.Apply(Theme, primary);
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
                BackColor = Theme.Input, Margin = new Padding(0, 3, 0, 3)
            };
        }
    }

    internal sealed class DesktopMessage : SettingsDialog
    {
        private DesktopMessage(DesktopStyle theme, string title, string message, string confirm, string decline)
            : base(theme, title, 408)
        {
            AddTitle(title);
            if (message.Length <= 420)
            {
                AddWide(new Label { Text = message, ForeColor = Theme.Text, AutoSize = true,
                    MaximumSize = new Size(408, 0), Margin = new Padding(0, 3, 0, 0) });
            }
            else
            {
                AddWide(new TextBox { Text = message, Multiline = true, ReadOnly = true,
                    ForeColor = Theme.Text, BackColor = Theme.Input, Dock = DockStyle.Fill, Height = 112,
                    ScrollBars = ScrollBars.Vertical, BorderStyle = BorderStyle.FixedSingle });
            }
            var action = ActionButton(confirm ?? "Đóng", primary: true,
                glyph: confirm == null ? DesktopIcon.Close : DesktopIcon.Check);
            action.DialogResult = confirm == null ? DialogResult.OK : DialogResult.Yes;
            AcceptButton = action;
            if (confirm == null)
            {
                CancelButton = action;
                AddFooter(action);
            }
            else
            {
                var cancel = ActionButton(decline ?? "Hủy");
                cancel.DialogResult = decline == null ? DialogResult.Cancel : DialogResult.No;
                CancelButton = cancel;
                AddFooter(action, cancel);
            }
        }

        internal static DialogResult Show(AppSettings settings, string title, string message,
            IWin32Window owner = null, string confirm = null, string decline = null)
        {
            return ShowWithTheme(DesktopStyle.For(settings.DarkTheme), title, message, owner, confirm, decline);
        }

        internal static DialogResult ShowWithTheme(DesktopStyle theme, string title, string message,
            IWin32Window owner = null, string confirm = null, string decline = null)
        {
            using (var dialog = new DesktopMessage(theme, title, message, confirm, decline))
            {
                if (owner != null)
                    return dialog.ShowDialog(owner);
                dialog.StartPosition = FormStartPosition.CenterScreen;
                return dialog.ShowDialog();
            }
        }
    }

    internal sealed class DesktopColorDialog : SettingsDialog
    {
        private readonly NumericUpDown[] channels = new NumericUpDown[3];
        private readonly Panel preview = new Panel { Height = 46, Dock = DockStyle.Fill };
        private readonly DesktopSlider hue = new DesktopSlider { Maximum = 359, SmallChange = 1, LargeChange = 30,
            TickStyle = TickStyle.None, AutoSize = false, Height = 28, Dock = DockStyle.Fill, AccessibleName = "Sắc độ",
            HueSpectrum = true };
        private readonly ColorPlane plane = new ColorPlane();
        private readonly TextBox hex;
        private readonly Button save;
        private bool updating;

        internal Color Color { get; private set; }

        internal DesktopColorDialog(AppSettings settings) : base(settings, "Màu tùy chỉnh", 340)
        {
            AddTitle("Màu tùy chỉnh");
            plane.Changed += (sender, e) => SetColor(plane.SelectedColor, syncPicker: false);
            AddWide(plane);
            hue.Apply(Theme);
            hue.ValueChanged += (sender, e) =>
            {
                if (updating)
                    return;
                plane.Hue = hue.Value;
                plane.Invalidate();
                SetColor(plane.SelectedColor, syncPicker: false);
            };
            AddRow("Sắc độ", hue);
            preview.AccessibleName = "Màu xem trước";
            preview.Paint += (sender, e) =>
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                using (var path = DesktopStyle.Rounded(new Rectangle(0, 0, preview.Width, preview.Height), 8))
                using (var fill = new SolidBrush(Color))
                    e.Graphics.FillPath(fill, path);
            };
            AddWide(preview);
            hex = KeyInput("");
            hex.MaxLength = 7;
            hex.AccessibleName = "Mã màu HEX";
            AddRow("Mã màu HEX", hex);
            string[] captions = { "Đỏ", "Lục", "Lam" };
            for (int i = 0; i < channels.Length; i++)
            {
                var input = new NumericUpDown { Maximum = 255, BackColor = Theme.Input, ForeColor = Theme.Text,
                    Anchor = AnchorStyles.Left | AnchorStyles.Right, AccessibleName = captions[i] };
                channels[i] = input;
                input.ValueChanged += (sender, e) => UpdateFromRgb();
                AddRow(captions[i], input);
            }
            save = ActionButton("Chọn màu", primary: true, glyph: DesktopIcon.Check);
            save.DialogResult = DialogResult.OK;
            var cancel = ActionButton("Hủy");
            cancel.DialogResult = DialogResult.Cancel;
            AcceptButton = save;
            CancelButton = cancel;
            AddFooter(save, cancel);
            SetColor(settings.DrawColor);
            hex.TextChanged += (sender, e) =>
            {
                if (updating)
                    return;
                string value = hex.Text.TrimStart('#');
                if (value.Length == 6 && int.TryParse(value, System.Globalization.NumberStyles.HexNumber,
                    System.Globalization.CultureInfo.InvariantCulture, out int rgb))
                    SetColor(Color.FromArgb(255, Color.FromArgb(rgb)), false);
                else
                    save.Enabled = false;
            };
        }

        private void UpdateFromRgb()
        {
            if (updating)
                return;
            SetColor(Color.FromArgb((int)channels[0].Value, (int)channels[1].Value, (int)channels[2].Value));
        }

        private void SetColor(Color color, bool updateHex = true, bool syncPicker = true)
        {
            updating = true;
            Color = color;
            channels[0].Value = color.R;
            channels[1].Value = color.G;
            channels[2].Value = color.B;
            if (updateHex)
                hex.Text = string.Format("#{0:X2}{1:X2}{2:X2}", color.R, color.G, color.B);
            if (syncPicker)
            {
                plane.UpdateColor(color);
                hue.Value = (int)plane.Hue;
            }
            updating = false;
            save.Enabled = true;
            preview.Invalidate();
        }

        private sealed class ColorPlane : Control
        {
            private float saturation, brightness;
            internal float Hue { get; set; }
            internal event EventHandler Changed;
            internal Color SelectedColor => FromHsv(Hue, saturation, brightness);

            internal ColorPlane()
            {
                Height = 124;
                Dock = DockStyle.Fill;
                Cursor = Cursors.Cross;
                AccessibleName = "Độ bão hòa và độ sáng. Dùng phím mũi tên để điều chỉnh.";
                TabStop = true;
                SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                    ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw | ControlStyles.Selectable, true);
            }

            internal void UpdateColor(Color color)
            {
                int max = Math.Max(color.R, Math.Max(color.G, color.B));
                int min = Math.Min(color.R, Math.Min(color.G, color.B));
                if (max > min)
                    Hue = color.GetHue();
                brightness = max / 255f;
                saturation = max == 0 ? 0 : (max - min) / (float)max;
                Invalidate();
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                if (Width < 2 || Height < 2)
                    return;
                var graphics = e.Graphics;
                graphics.Clear(Parent.BackColor);
                graphics.SmoothingMode = SmoothingMode.AntiAlias;
                using (var path = DesktopStyle.Rounded(ClientRectangle, 8))
                using (var shade = new LinearGradientBrush(ClientRectangle, Color.White, FromHsv(Hue, 1, 1), 0f))
                using (var light = new LinearGradientBrush(ClientRectangle, Color.FromArgb(0, 0, 0, 0), Color.Black, 90f))
                {
                    graphics.FillPath(shade, path);
                    graphics.FillPath(light, path);
                }
                float x = Math.Max(7, Math.Min(Width - 7, saturation * Width));
                float y = Math.Max(7, Math.Min(Height - 7, (1 - brightness) * Height));
                using (var outer = new Pen(Color.Black, 3))
                using (var inner = new Pen(Color.White, 1))
                {
                    graphics.DrawEllipse(outer, x - 5, y - 5, 10, 10);
                    graphics.DrawEllipse(inner, x - 5, y - 5, 10, 10);
                }
                if (Focused && ShowFocusCues)
                    ControlPaint.DrawFocusRectangle(graphics, ClientRectangle);
            }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                base.OnMouseDown(e);
                if (e.Button == MouseButtons.Left)
                {
                    Focus();
                    UpdateFromPointer(e.Location);
                }
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                base.OnMouseMove(e);
                if (e.Button == MouseButtons.Left && Capture)
                    UpdateFromPointer(e.Location);
            }

            private void UpdateFromPointer(Point pixel)
            {
                UpdatePosition(pixel.X / (float)Math.Max(1, Width - 1), 1 - pixel.Y / (float)Math.Max(1, Height - 1));
            }

            protected override bool IsInputKey(Keys keyData)
            {
                return IsArrow(keyData & Keys.KeyCode) || base.IsInputKey(keyData);
            }

            protected override void OnKeyDown(KeyEventArgs e)
            {
                base.OnKeyDown(e);
                if (IsArrow(e.KeyCode))
                {
                    float step = e.Shift ? 0.1f : 0.01f;
                    UpdatePosition(saturation + (e.KeyCode == Keys.Left ? -step : e.KeyCode == Keys.Right ? step : 0),
                        brightness + (e.KeyCode == Keys.Down ? -step : e.KeyCode == Keys.Up ? step : 0));
                    e.Handled = true;
                }
            }

            private static bool IsArrow(Keys key) => key >= Keys.Left && key <= Keys.Down;

            private void UpdatePosition(float horizontal, float vertical)
            {
                saturation = Math.Max(0, Math.Min(1, horizontal));
                brightness = Math.Max(0, Math.Min(1, vertical));
                Invalidate();
                Changed?.Invoke(this, EventArgs.Empty);
            }

            private static Color FromHsv(float hue, float saturation, float brightness)
            {
                int Channel(int offset)
                {
                    float phase = (offset + hue / 60) % 6;
                    float chroma = Math.Max(0, Math.Min(phase, Math.Min(4 - phase, 1)));
                    return (int)Math.Round(255 * brightness * (1 - saturation * chroma));
                }
                return Color.FromArgb(Channel(5), Channel(3), Channel(1));
            }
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
            AddTitle("Gán phím tắt");
            AddWide(new Label { Text = "Bấm tổ hợp phím hoặc nhập trực tiếp vào ô.", AutoSize = true, ForeColor = Theme.Muted });
            AddHeading("Chụp màn hình");
            AddInput(0, settings.CaptureHotkey);
            AddHeading("Trình chỉnh sửa");
            for (int i = 1; i < Actions.Length; i++)
                AddInput(i, settings.EditorHotkeys[Actions[i]]);

            feedback = new Label { AutoSize = true, MinimumSize = new Size(0, 24), Padding = new Padding(0, 8, 0, 0),
                ForeColor = Theme.Accent, MaximumSize = new Size(475, 0) };
            AddWide(feedback);
            save = ActionButton("Lưu", Save, true, DesktopIcon.Save);
            var cancel = ActionButton("Hủy");
            cancel.DialogResult = DialogResult.Cancel;
            CancelButton = cancel;
            AcceptButton = save;
            AddFooter(save, cancel, ActionButton("Khôi phục mặc định", Reset, glyph: DesktopIcon.Refresh));
            foreach (var input in inputs)
                input.TextChanged += (sender, args) => ValidateInputs(null);
            ValidateInputs(null);
        }

        private void AddInput(int index, string value)
        {
            var field = new DesktopField
            {
                Glyph = DesktopIcon.Keyboard, Anchor = AnchorStyles.Left | AnchorStyles.Right,
                Margin = new Padding(0, 2, 0, 2)
            };
            field.ApplyTheme(Theme);
            var input = field.Input;
            input.Text = value;
            input.AccessibleName = Captions[index];
            input.KeyDown += (sender, args) => RecordKey(index, input, args);
            AddRow(Captions[index], field);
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
            AddTitle("ScreenShotTool");
            AddWide(new Label { Text = "Phiên bản " + Program.VersionText, AutoSize = true, ForeColor = Theme.Muted });
            AddHeading("Chụp màn hình");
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
            }, glyph: DesktopIcon.Keyboard), ActionButton("GitHub", () => NativeUpdater.OpenBrowser(NativeUpdater.RepositoryUrl, settings),
                glyph: DesktopIcon.Code), ActionButton("Giấy phép WebP", ShowWebpLicense, glyph: DesktopIcon.Document));
        }

        private void ShowWebpLicense()
        {
            using (var stream = typeof(Program).Assembly.GetManifestResourceStream("ScreenShotToolNative.EditorWebPLicense.txt"))
            using (var reader = new StreamReader(stream))
            using (var dialog = new Form { Text = "Giấy phép libwebp", StartPosition = FormStartPosition.CenterParent,
                Size = new Size(620, 500), Padding = new Padding(16), BackColor = Theme.Window,
                Font = DesktopStyle.Body, Icon = DesktopIcons.AppIcon })
            {
                dialog.HandleCreated += (sender, args) => Theme.ApplyCaption(dialog);
                dialog.Controls.Add(new TextBox
                {
                    Dock = DockStyle.Fill, Multiline = true, ReadOnly = true,
                    BackColor = Theme.Input, ForeColor = Theme.Text, BorderStyle = BorderStyle.FixedSingle,
                    ScrollBars = ScrollBars.Vertical, Text = reader.ReadToEnd()
                });
                dialog.ShowDialog(this);
            }
        }
    }
}
