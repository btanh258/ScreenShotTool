using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    public sealed partial class EditorForm : Form
    {
        private const int ButtonHeight = 38;
        private const int ToolButtonHeight = 42;
        private const int ToolButtonWidth = 126;
        private const int PropertiesWidth = 292;
        private const int PropertiesContentWidth = 244;
        private const int ActionButtonGap = 6;

        private static readonly string[] ToolNames =
            { "Chọn", "Cắt", "Xóa", "Bút", "Dạ quang", "Chữ nhật", "Oval", "Mũi tên", "Văn bản", "Làm mờ" };
        private static readonly DesktopIcon[] ToolIcons =
        {
            DesktopIcon.Select, DesktopIcon.Crop, DesktopIcon.Erase, DesktopIcon.Pen, DesktopIcon.Highlighter,
            DesktopIcon.Rectangle, DesktopIcon.Ellipse, DesktopIcon.Arrow, DesktopIcon.Text, DesktopIcon.Blur
        };
        private static readonly string[] ToolHints =
        {
            "Ctrl+bấm để chọn nhiều · kéo để quét chọn",
            "Kéo vùng cần giữ · Enter để cắt · Esc để hủy",
            "Kéo vùng cần xóa pixel nền",
            "Kéo để vẽ · Shift để khóa trục",
            "Kéo để tô sáng",
            "Kéo để vẽ khung",
            "Kéo để vẽ oval · Shift để vẽ hình tròn",
            "Kéo từ gốc tới đỉnh · Shift để khóa trục",
            "Bấm để nhập · Enter để lưu · Esc để hủy",
            "Kéo vùng cần làm mờ"
        };
        private static readonly Color[] Swatches =
        {
            Color.Red, Color.Orange, Color.Yellow, Color.FromArgb(0, 170, 0),
            Color.FromArgb(0, 136, 255), Color.FromArgb(170, 0, 255), Color.Black, Color.White
        };
        private static readonly Random RandomColor = new Random();

        private readonly AppSettings settings;
        private readonly List<Button> buttons = new List<Button>();
        private readonly List<Button> tools = new List<Button>();
        private readonly List<Button> colorSwatches = new List<Button>();
        private readonly HashSet<int> selected = new HashSet<int>();
        private readonly Panel workspace = new Panel();
        private readonly Panel inspector = new Panel();
        private readonly Panel rail = new Panel();
        private readonly Panel header = new Panel();
        private readonly Panel status = new Panel();
        private readonly Label title = new Label();
        private readonly Label toolStatus = new Label();
        private readonly Label metrics = new Label();
        private readonly Label positionStatus = new Label();
        private readonly Label zoomStatus = new Label();
        private readonly Button currentColor;
        private readonly Button panelToggle;
        private readonly DesktopButton themeButton;
        private readonly Button closeDrawer;
        private readonly Button copyButton;
        private readonly Button undoButton;
        private readonly Button redoButton;
        private readonly DesktopNumberField strokeWidth = new DesktopNumberField(1, 50, "Độ dày nét");
        private readonly DesktopSlider strokeSlider = new DesktopSlider();
        private readonly DesktopToggleButton textBackground = new DesktopToggleButton();
        private readonly ToolTip toolTip = new ToolTip();
        private readonly Timer copyFeedback = new Timer { Interval = 2000 };
        private readonly EditorCanvas canvas;

        private EditorDocument document;
        private EditorTool activeTool;
        private string imageName = "";
        private bool wideInspector = true;
        private bool inspectorVisible = true;
        private bool drawerVisible;
        private bool syncingControls;
        private bool dark;
        private bool cleanedUp;
        private DesktopStyle theme;
        private Color chrome, panel, stage, foreground, muted, border, accent;
        private Hotkey undoKey, redoKey, deleteKey, editTextKey;

        public EditorForm(Bitmap image, AppSettings settings)
        {
            if (image == null) throw new ArgumentNullException(nameof(image));
            if (settings == null) throw new ArgumentNullException(nameof(settings));
            this.settings = settings;
            document = new EditorDocument(image);
            canvas = new EditorCanvas(this);

            SuspendLayout();
            AutoScaleMode = AutoScaleMode.Dpi;
            AutoScaleDimensions = new SizeF(96, 96);
            Font = DesktopStyle.Body;
            Text = "ScreenShotTool";
            Icon = DesktopIcons.AppIcon;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(1180, 740);
            MinimumSize = new Size(760, 520);
            WindowState = FormWindowState.Maximized;
            KeyPreview = true;
            workspace.Name = "Workspace";
            inspector.Name = "Inspector";
            rail.Name = "ToolRail";

            header.Height = 64;
            header.Dock = DockStyle.Top;
            var actions = new FlowLayoutPanel
            {
                Dock = DockStyle.Right, AutoSize = true, WrapContents = false, Padding = new Padding(0, 12, 12, 0)
            };
            actions.Controls.Add(ActionButton("Mở ảnh", OpenImage, "Mở ảnh (Ctrl+O)", 88, DesktopIcon.Folder));
            actions.Controls.Add(ActionButton("Lưu", SaveImage, "Lưu ảnh (Ctrl+S)", 67, DesktopIcon.Save));
            copyButton = ActionButton("Sao chép", CopyImage, "Sao chép ảnh (Ctrl+C)", 104, DesktopIcon.Copy);
            actions.Controls.Add(copyButton);
            actions.Controls.Add(ActionButton("Ghim", PinImage, "Ghim ảnh đã chỉnh sửa", 73, DesktopIcon.Pin));
            themeButton = ActionButton("", ToggleTheme, "Đổi giao diện sáng / tối", 42, DesktopIcon.Moon);
            actions.Controls.Add(themeButton);
            panelToggle = ActionButton("", ToggleInspector, "Bảng thuộc tính", 42, DesktopIcon.Panel);
            actions.Controls.Add(panelToggle);
            actions.Controls.Add(ActionButton("", About, "Thông tin và phím tắt", 42, DesktopIcon.Info));
            title.Text = "ScreenShotTool";
            title.Font = DesktopStyle.Heading;
            title.TextAlign = ContentAlignment.MiddleLeft;
            title.Padding = new Padding(14, 0, 0, 0);
            title.Dock = DockStyle.Fill;
            title.AutoEllipsis = true;
            header.Controls.Add(title);
            header.Controls.Add(actions);

            rail.Dock = DockStyle.Left;
            rail.Width = 160;
            rail.AutoScroll = true;
            var railRows = new FlowLayoutPanel
            {
                FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoSize = true,
                Dock = DockStyle.Top, Padding = new Padding(8, 9, 8, 8)
            };
            for (int index = 0; index < ToolNames.Length; index++)
            {
                var tool = (EditorTool)index;
                var button = ActionButton(ToolNames[index], () => SetTool(tool),
                    ToolNames[index] + " (" + ((index + 1) % 10) + ") · " + ToolHints[index], ToolButtonWidth, ToolIcons[index]);
                button.TextAlign = ContentAlignment.MiddleLeft;
                button.Quiet = true;
                button.Height = ToolButtonHeight;
                button.Margin = new Padding(0, 0, 0, 3);
                tools.Add(button);
                railRows.Controls.Add(button);
            }
            var shortcuts = ActionButton("Phím tắt", () => settings.ShowEditorSettings(this),
                "Gán phím tắt", ToolButtonWidth, DesktopIcon.Keyboard);
            shortcuts.TextAlign = ContentAlignment.MiddleLeft;
            shortcuts.Quiet = true;
            shortcuts.Height = ToolButtonHeight;
            shortcuts.Margin = new Padding(0, 10, 0, 0);
            railRows.Controls.Add(shortcuts);
            rail.Controls.Add(railRows);

            status.Dock = DockStyle.Bottom;
            status.Height = 28;
            toolStatus.AutoEllipsis = true;
            toolStatus.TextAlign = ContentAlignment.MiddleLeft;
            toolStatus.Padding = new Padding(10, 0, 0, 0);
            toolStatus.Dock = DockStyle.Fill;
            metrics.Dock = DockStyle.Right;
            metrics.AutoSize = false;
            metrics.Width = 254;
            metrics.Padding = new Padding(0, 0, 10, 0);
            metrics.TextAlign = ContentAlignment.MiddleRight;
            status.Controls.Add(toolStatus);
            status.Controls.Add(metrics);

            inspector.AutoScroll = true;
            inspector.Padding = new Padding(14, 10, 12, 10);
            var inspectorRows = new FlowLayoutPanel
            {
                Dock = DockStyle.Top, FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoSize = true
            };
            var inspectorTitle = LabelFor("Thuộc tính", true);
            inspectorTitle.Width = 204;
            inspectorTitle.Height = ButtonHeight;
            closeDrawer = ActionButton("", ToggleInspector, "Đóng bảng thuộc tính (Esc)", 40, DesktopIcon.Close);
            closeDrawer.Margin = Padding.Empty;
            inspectorRows.Controls.Add(Row(inspectorTitle, closeDrawer));
            AddHeading(inspectorRows, "Lịch sử");
            undoButton = ActionButton("", Undo, "Hoàn tác", 44, DesktopIcon.Undo);
            redoButton = ActionButton("", Redo, "Làm lại", 44, DesktopIcon.Redo);
            positionStatus.Width = 144;
            positionStatus.Height = ButtonHeight;
            positionStatus.Margin = Padding.Empty;
            positionStatus.TextAlign = ContentAlignment.MiddleRight;
            inspectorRows.Controls.Add(Row(undoButton, redoButton, positionStatus));

            AddHeading(inspectorRows, "Nét vẽ");
            strokeWidth.Width = 112;
            strokeWidth.Height = ButtonHeight;
            strokeWidth.Margin = Padding.Empty;
            strokeWidth.Anchor = AnchorStyles.None;
            strokeWidth.ValueChanged += (sender, args) => ChangeWidth(strokeWidth.Value);
            strokeSlider.Minimum = 1;
            strokeSlider.Maximum = 50;
            strokeSlider.TickStyle = TickStyle.None;
            strokeSlider.AutoSize = false;
            strokeSlider.Width = 126;
            strokeSlider.Height = ButtonHeight;
            strokeSlider.Margin = new Padding(0, 0, 6, 0);
            strokeSlider.AccessibleName = "Thanh chỉnh độ dày nét";
            strokeSlider.ValueChanged += (sender, args) => ChangeWidth(strokeSlider.Value);
            toolTip.SetToolTip(strokeSlider, "Độ dày nét (1–50) · cuộn chuột trên ảnh để đổi");
            inspectorRows.Controls.Add(Row(strokeSlider, strokeWidth));

            AddHeading(inspectorRows, "Màu sắc");
            var palette = Row();
            for (int index = 0; index < Swatches.Length; index++)
            {
                Color ink = Swatches[index];
                Button swatch = ActionButton("", () => ChangeColor(ink), Hex(ink), 27);
                swatch.Height = 34;
                swatch.Margin = new Padding(0, 0, index + 1 == Swatches.Length ? 0 : 4, 0);
                swatch.Tag = ink;
                palette.Controls.Add(swatch);
                colorSwatches.Add(swatch);
            }
            inspectorRows.Controls.Add(palette);
            const int colorActionWidth = (PropertiesContentWidth - ActionButtonGap) / 2;
            Button random = ActionButton("", ChooseRandomColor, "Màu ngẫu nhiên", colorActionWidth, DesktopIcon.Shuffle);
            currentColor = ActionButton("", ChooseColor, "Màu đang dùng", colorActionWidth);
            currentColor.Margin = Padding.Empty;
            currentColor.Name = "CurrentColor";
            currentColor.AccessibleName = "Màu đang dùng";
            currentColor.MouseWheel += (sender, args) => CyclePalette(args.Delta);
            inspectorRows.Controls.Add(Row(random, currentColor));

            AddHeading(inspectorRows, "Văn bản");
            textBackground.Text = "Tô nền chữ";
            textBackground.Font = DesktopStyle.ControlLabel;
            textBackground.AccessibleName = textBackground.Text;
            textBackground.Glyph = DesktopIcon.Text;
            textBackground.Size = new Size(PropertiesContentWidth, ToolButtonHeight);
            textBackground.Margin = Padding.Empty;
            textBackground.CheckedChanged += (sender, args) => ChangeTextBackground();
            inspectorRows.Controls.Add(textBackground);

            AddHeading(inspectorRows, "Thu phóng");
            zoomStatus.Width = 52;
            zoomStatus.Height = ButtonHeight;
            zoomStatus.Margin = Padding.Empty;
            zoomStatus.TextAlign = ContentAlignment.MiddleRight;
            inspectorRows.Controls.Add(Row(
                ActionButton("", () => canvas.ChangeZoom(0.8f), "Thu nhỏ (Ctrl+cuộn chuột)", 42, DesktopIcon.ZoomOut),
                ActionButton("1:1", () => canvas.SetZoom(1), "Về tỉ lệ 1:1", 42),
                ActionButton("", () => canvas.ChangeZoom(1.25f), "Phóng to (Ctrl+cuộn chuột)", 42, DesktopIcon.ZoomIn),
                ActionButton("", canvas.Fit, "Vừa khung (Ctrl+0)", 42, DesktopIcon.Fit), zoomStatus));

            AddHeading(inspectorRows, "Biến đổi");
            inspectorRows.Controls.Add(Row(
                ActionButton("", () => Transform(EditorTransform.FlipHorizontal), "Lật ngang", 55, DesktopIcon.FlipHorizontal),
                ActionButton("", () => Transform(EditorTransform.FlipVertical), "Lật dọc", 55, DesktopIcon.FlipVertical),
                ActionButton("", () => Transform(EditorTransform.RotateLeft), "Xoay trái 90°", 55, DesktopIcon.RotateLeft),
                ActionButton("", () => Transform(EditorTransform.RotateRight), "Xoay phải 90°", 55, DesktopIcon.RotateRight)));
            Label transformHint = LabelFor("Áp dụng cho vùng chọn hoặc toàn ảnh.", false);
            transformHint.MaximumSize = new Size(PropertiesContentWidth, 0);
            transformHint.AutoSize = true;
            transformHint.Margin = new Padding(0, 4, 0, 4);
            inspectorRows.Controls.Add(transformHint);
            inspector.Controls.Add(inspectorRows);

            workspace.Dock = DockStyle.Fill;
            workspace.Resize += (sender, args) => LayoutWorkspace();
            workspace.Controls.Add(canvas);
            workspace.Controls.Add(inspector);
            inspector.BringToFront();
            Controls.Add(workspace);
            Controls.Add(rail);
            Controls.Add(status);
            Controls.Add(header);
            copyFeedback.Tick += (sender, args) =>
            {
                copyFeedback.Stop();
                copyButton.Text = "Sao chép";
            };
            settings.Changed += RefreshSettings;
            ApplyTheme();
            RefreshSettings();
            SetTool(EditorTool.Select);
            RefreshDocument();
            ResumeLayout(true);
        }

        protected override void OnShown(EventArgs args)
        {
            base.OnShown(args);
            LayoutWorkspace();
            canvas.Fit();
            canvas.Focus();
        }

        protected override void OnHandleCreated(EventArgs args)
        {
            base.OnHandleCreated(args);
            UpdateTitleBar();
        }

        private DesktopButton ActionButton(string label, Action click, string hint, int width, DesktopIcon glyph = DesktopIcon.None)
        {
            var button = new DesktopButton
            {
                Text = label, Width = width, Height = ButtonHeight, Font = DesktopStyle.ControlLabel,
                TabStop = true, Margin = new Padding(0, 0, ActionButtonGap, 0),
                AccessibleName = hint, Glyph = glyph
            };
            button.Click += (sender, args) => click();
            toolTip.SetToolTip(button, hint);
            buttons.Add(button);
            return button;
        }

        private Label LabelFor(string text, bool bold)
        {
            return new Label
            {
                Text = text, Height = 26, AutoSize = !bold, Margin = Padding.Empty,
                Font = bold ? DesktopStyle.Heading : Font,
                TextAlign = ContentAlignment.MiddleLeft
            };
        }

        private static FlowLayoutPanel Row(params Control[] controls)
        {
            var row = new FlowLayoutPanel
            {
                AutoSize = true, WrapContents = false, Margin = new Padding(0, 0, 0, 2)
            };
            row.Controls.AddRange(controls);
            return row;
        }

        private void AddHeading(FlowLayoutPanel rows, string text)
        {
            Label heading = LabelFor(text, true);
            heading.Width = PropertiesContentWidth;
            heading.Margin = new Padding(0, 8, 0, 0);
            rows.Controls.Add(heading);
        }

        private void LayoutWorkspace()
        {
            if (canvas == null || closeDrawer == null)
                return;
            // This handler runs during docking, when the workspace has its new width.
            bool wide = workspace.ClientSize.Width + rail.Width >= ScalePixels(1180);
            if (wide != wideInspector)
                drawerVisible = false;
            wideInspector = wide;
            bool show = wide ? inspectorVisible : drawerVisible;
            int inset = wide ? 0 : ScalePixels(6);
            int side = Math.Min(ScalePixels(PropertiesWidth), Math.Max(0, workspace.ClientSize.Width - 2 * inset));
            int canvasWidth = workspace.ClientSize.Width - (wide && show ? side : 0);
            int height = workspace.ClientSize.Height;
            canvas.SetBounds(0, 0, Math.Max(0, canvasWidth), Math.Max(0, height));
            inspector.Visible = show;
            if (show)
            {
                inspector.SetBounds(workspace.ClientSize.Width - side - inset, inset, side, Math.Max(0, height - 2 * inset));
                inspector.BringToFront();
            }
            closeDrawer.Visible = !wide;
            StyleButton(panelToggle, show);
        }

        private int ScalePixels(int value)
        {
            return value * DeviceDpi / 96;
        }

        private void ToggleInspector()
        {
            if (wideInspector)
                inspectorVisible = !inspectorVisible;
            else
                drawerVisible = !drawerVisible;
            LayoutWorkspace();
        }

        private void ToggleTheme()
        {
            settings.Theme = settings.DarkTheme ? "light" : "dark";
            settings.Save();
        }

        private void RefreshSettings()
        {
            undoKey = Hotkey.Parse(SettingKey("undo", "Ctrl+Z"), true);
            redoKey = Hotkey.Parse(SettingKey("redo", "Ctrl+Y"), true);
            deleteKey = Hotkey.Parse(SettingKey("delete", "Delete"), false);
            editTextKey = Hotkey.Parse(SettingKey("edit_text", "Double-click"), false, true);
            toolTip.SetToolTip(undoButton, "Hoàn tác (" + SettingKey("undo", "Ctrl+Z") + ")");
            toolTip.SetToolTip(redoButton, "Làm lại (" + SettingKey("redo", "Ctrl+Y") + ")");
            syncingControls = true;
            try
            {
                strokeWidth.Value = Math.Max(1, Math.Min(50, settings.DrawWidth));
                strokeSlider.Value = strokeWidth.Value;
            }
            finally
            {
                syncingControls = false;
            }
            if (settings.DarkTheme != dark)
                ApplyTheme();
            StyleSwatches();
            canvas.Invalidate();
        }

        private string SettingKey(string key, string defaultValue)
        {
            string value;
            return settings.EditorHotkeys.TryGetValue(key, out value) ? value : defaultValue;
        }

        private void ApplyTheme()
        {
            dark = settings.DarkTheme;
            theme = DesktopStyle.For(dark);
            themeButton.Glyph = dark ? DesktopIcon.Sun : DesktopIcon.Moon;
            chrome = theme.Window;
            panel = theme.Panel;
            stage = theme.Stage;
            foreground = theme.Text;
            muted = theme.Muted;
            border = theme.Line;
            accent = theme.Accent;
            ApplyControlTheme(this, chrome);
            ApplyControlTheme(rail, panel);
            ApplyControlTheme(status, panel);
            ApplyControlTheme(inspector, panel);
            ApplyControlTheme(canvas, stage);
            strokeWidth.ApplyTheme(theme);
            strokeSlider.Apply(theme);
            textBackground.ApplyTheme(theme);
            if (textEdit != null)
                StyleTextInput();
            foreach (Button button in buttons)
                StyleButton(button, button == copyButton);
            for (int index = 0; index < tools.Count; index++)
                StyleButton(tools[index], index == (int)activeTool);
            toolStatus.ForeColor = metrics.ForeColor = muted;
            StyleSwatches();
            UpdateTitleBar();
            LayoutWorkspace();
            canvas.Invalidate();
        }

        private void UpdateTitleBar()
        {
            (theme ?? DesktopStyle.For(dark)).ApplyCaption(this);
        }

        private void ApplyControlTheme(Control control, Color background)
        {
            if (!(control is ScrollBar))
            {
                control.BackColor = background;
                control.ForeColor = foreground;
            }
            foreach (Control child in control.Controls)
                ApplyControlTheme(child, background);
        }

        private void StyleButton(Button button, bool emphasized)
        {
            ((DesktopButton)button).Apply(theme ?? DesktopStyle.For(dark), emphasized);
        }

        private void StyleSwatches()
        {
            foreach (Button swatch in colorSwatches)
            {
                Color color = (Color)swatch.Tag;
                swatch.BackColor = color;
                swatch.FlatAppearance.MouseOverBackColor = color;
                swatch.FlatAppearance.MouseDownBackColor = color;
                swatch.FlatAppearance.BorderColor = color.ToArgb() == settings.DrawColor.ToArgb() ? accent : border;
                swatch.FlatAppearance.BorderSize = color.ToArgb() == settings.DrawColor.ToArgb() ? 2 : 1;
            }
            Color chosen = settings.DrawColor;
            currentColor.BackColor = chosen;
            currentColor.FlatAppearance.MouseOverBackColor = chosen;
            currentColor.FlatAppearance.MouseDownBackColor = chosen;
            currentColor.FlatAppearance.BorderColor = border;
            currentColor.AccessibleDescription = Hex(chosen);
            toolTip.SetToolTip(currentColor, "Màu đang dùng " + Hex(chosen) + " · Bấm để chọn màu");
        }

        private void SetTool(EditorTool tool)
        {
            CommitText();
            CancelGesture();
            activeTool = tool;
            crop = Rectangle.Empty;
            if (tool != EditorTool.Select)
                selected.Clear();
            for (int index = 0; index < tools.Count; index++)
                StyleButton(tools[index], index == (int)tool);
            toolStatus.Text = ToolHints[(int)tool];
            canvas.Cursor = tool == EditorTool.Select ? Cursors.Default : Cursors.Cross;
            canvas.Focus();
            RefreshDocument();
        }

        private void ChangeWidth(int width)
        {
            if (syncingControls || width == settings.DrawWidth || width < 1 || width > 50)
                return;
            settings.DrawWidth = width;
            settings.Save();
        }

        private void ChooseColor()
        {
            using (var dialog = new DesktopColorDialog(settings))
            {
                if (dialog.ShowDialog(this) == DialogResult.OK)
                    ChangeColor(dialog.Color);
            }
        }

        private void ChooseRandomColor()
        {
            ChangeColor(Color.FromArgb(RandomColor.Next(256), RandomColor.Next(256), RandomColor.Next(256)));
        }

        private void CyclePalette(int delta)
        {
            int index = Array.FindIndex(Swatches, color => color.ToArgb() == settings.DrawColor.ToArgb());
            ChangeColor(Swatches[(index + Swatches.Length + Math.Sign(delta)) % Swatches.Length]);
        }

        private static string Hex(Color color)
        {
            return string.Format("#{0:X2}{1:X2}{2:X2}", color.R, color.G, color.B);
        }

        private void ChangeColor(Color color)
        {
            if (color.ToArgb() == settings.DrawColor.ToArgb() && selected.Count == 0)
                return;
            CommitText();
            settings.DrawColor = color;
            settings.Save();
            UpdateSelected(annotation => annotation.Pixels == null ? annotation.WithColor(color) : annotation);
            canvas.Focus();
        }

        private void ChangeTextBackground()
        {
            if (syncingControls)
                return;
            if (textEdit != null)
            {
                pendingText = pendingText.WithText(pendingText.Text, textBackground.Checked);
                StyleTextInput();
                RefreshTextPreview();
                textEdit.Focus();
                return;
            }
            UpdateSelected(annotation => annotation.Tool == EditorTool.Text
                ? annotation.WithText(annotation.Text, textBackground.Checked) : annotation);
            canvas.Invalidate();
        }

        private void About()
        {
            using (var dialog = new AboutDialog(settings))
                dialog.ShowDialog(this);
        }

        private void OpenImage()
        {
            CommitText();
            using (var dialog = new OpenFileDialog { Filter = EditorImageFiles.OpenFilter, Title = "Mở ảnh" })
            {
                if (dialog.ShowDialog(this) != DialogResult.OK)
                    return;
                try
                {
                    var loaded = new EditorDocument(EditorImageFiles.Load(dialog.FileName));
                    EditorDocument previous = document;
                    document = loaded;
                    previous.Dispose();
                    imageName = System.IO.Path.GetFileName(dialog.FileName);
                    CancelGesture();
                    crop = Rectangle.Empty;
                    selected.Clear();
                    canvas.Fit();
                    RefreshDocument();
                }
                catch (Exception error)
                {
                    ShowFileError("Không mở được ảnh", error);
                }
            }
        }

        private void SaveImage()
        {
            CommitText();
            using (var dialog = new SaveFileDialog
            {
                Filter = EditorImageFiles.SaveFilter, AddExtension = true, DefaultExt = "png",
                Title = "Lưu ảnh", FileName = string.IsNullOrEmpty(imageName) ? "ScreenShot" : System.IO.Path.GetFileNameWithoutExtension(imageName)
            })
            {
                if (dialog.ShowDialog(this) != DialogResult.OK)
                    return;
                try
                {
                    using (Bitmap rendered = document.Render())
                        EditorImageFiles.Save(rendered, dialog.FileName);
                }
                catch (Exception error)
                {
                    ShowFileError("Không lưu được ảnh", error);
                    return;
                }
                if (DesktopMessage.Show(settings, "Đã lưu ảnh", dialog.FileName,
                    this, "Tiếp tục chỉnh sửa", "Đóng editor") == DialogResult.No)
                    Close();
            }
        }

        private void ShowFileError(string title, Exception error)
        {
            settings.Log(title + ". " + error);
            DesktopMessage.Show(settings, title, error.Message, this);
        }

        private void CopyImage()
        {
            CommitText();
            copyFeedback.Stop();
            try
            {
                using (Bitmap rendered = document.Render())
                    CaptureService.Copy(rendered);
                copyButton.Text = "Đã chép";
            }
            catch (Exception error)
            {
                copyButton.Text = "Lỗi sao chép";
                settings.Log("Không sao chép được ảnh. " + error);
            }
            copyFeedback.Start();
        }

        private void PinImage()
        {
            CommitText();
            CaptureService.Pin(document.Render(), dark);
        }

        private void Undo()
        {
            CommitText();
            ResetSelection();
            if (document.Undo())
                RefreshDocument();
        }

        private void Redo()
        {
            CancelText();
            ResetSelection();
            if (document.Redo())
                RefreshDocument();
        }

        private void ResetSelection()
        {
            CancelGesture();
            crop = Rectangle.Empty;
            selected.Clear();
            canvas.Invalidate();
        }

        private void Transform(EditorTransform operation)
        {
            CommitText();
            CancelGesture();
            crop = Rectangle.Empty;
            using (Graphics graphics = canvas.CreateGraphics())
                document.Transform(operation, selected, graphics);
            RefreshDocument();
        }

        private void RefreshDocument()
        {
            title.Text = string.IsNullOrEmpty(imageName) ? "ScreenShotTool" : imageName + "  ·  ScreenShotTool";
            Text = title.Text;
            undoButton.Enabled = document.Position > 0;
            redoButton.Enabled = document.Position < document.LastPosition;
            positionStatus.Text = (document.Position + 1) + " / " + (document.LastPosition + 1);
            canvas.RefreshView();
            RefreshMetrics();
        }

        private void RefreshMetrics()
        {
            if (document == null)
                return;
            string zoom = Math.Round(canvas.Zoom * 100) + "%";
            zoomStatus.Text = zoom;
            string cursor = cursorPixel.HasValue ? "   ·   " + (int)cursorPixel.Value.X + ", " + (int)cursorPixel.Value.Y : "";
            string selection = crop.IsEmpty ? (selected.Count > 0 ? "   ·   " + selected.Count + " mục" : "")
                : "   ·   " + crop.Width + " × " + crop.Height;
            metrics.Text = zoom + "   ·   " + document.Image.Width + " × " + document.Image.Height + cursor + selection;
        }

        private void UpdateSelected(Func<EditorAnnotation, EditorAnnotation> edit)
        {
            if (selected.Count == 0)
                return;
            var changed = (EditorAnnotation[])document.Annotations.Clone();
            bool modified = false;
            foreach (int index in selected)
            {
                EditorAnnotation previous = changed[index];
                changed[index] = edit(previous);
                modified |= previous != changed[index];
            }
            if (modified)
            {
                document.Commit(changed);
                RefreshDocument();
            }
        }

        private void DeleteSelection()
        {
            if (selected.Count == 0)
                return;
            document.Commit(document.Annotations.Where((annotation, index) => !selected.Contains(index)).ToArray());
            selected.Clear();
            RefreshDocument();
        }

        [DllImport("user32.dll")]
        private static extern short GetKeyState(Keys key);

        private static bool Matches(Hotkey hotkey, Keys keyData)
        {
            if (hotkey == null || (keyData & Keys.KeyCode) != hotkey.Key)
                return false;
            int modifiers = 0;
            if ((keyData & Keys.Alt) != 0) modifiers |= 1;
            if ((keyData & Keys.Control) != 0) modifiers |= 2;
            if ((keyData & Keys.Shift) != 0) modifiers |= 4;
            if (GetKeyState(Keys.LWin) < 0 || GetKeyState(Keys.RWin) < 0) modifiers |= 8;
            return modifiers == hotkey.Modifiers;
        }

        protected override bool ProcessCmdKey(ref Message message, Keys keyData)
        {
            if (textEdit != null)
            {
                if (keyData == Keys.Enter) { CommitText(); canvas.Focus(); return true; }
                if (keyData == Keys.Escape) { CancelText(); canvas.Focus(); return true; }
                return base.ProcessCmdKey(ref message, keyData);
            }
            if (strokeWidth.Input.Focused && (keyData == (Keys.Control | Keys.A) ||
                keyData == (Keys.Control | Keys.C) || keyData == (Keys.Control | Keys.X) || keyData == (Keys.Control | Keys.V)))
                return base.ProcessCmdKey(ref message, keyData);
            if (Matches(undoKey, keyData)) { Undo(); return true; }
            if (Matches(redoKey, keyData)) { Redo(); return true; }
            if (Matches(deleteKey, keyData)) { DeleteSelection(); return true; }
            if (Matches(editTextKey, keyData)) { EditSelectedText(); return true; }

            switch (keyData)
            {
                case Keys.Control | Keys.C: CopyImage(); return true;
                case Keys.Control | Keys.S: SaveImage(); return true;
                case Keys.Control | Keys.O: OpenImage(); return true;
                case Keys.Control | Keys.D0: canvas.Fit(); return true;
                case Keys.Control | Keys.A:
                    selected.UnionWith(Enumerable.Range(0, document.Annotations.Length));
                    canvas.Invalidate();
                    RefreshMetrics();
                    return true;
                case Keys.Enter:
                    if (crop.IsEmpty) break;
                    document.Crop(crop);
                    crop = Rectangle.Empty;
                    selected.Clear();
                    RefreshDocument();
                    return true;
                case Keys.Escape:
                    if (drawerVisible)
                        ToggleInspector();
                    ResetSelection();
                    RefreshMetrics();
                    return true;
            }
            if (strokeWidth.ContainsFocus)
                return base.ProcessCmdKey(ref message, keyData);
            if (keyData >= Keys.D0 && keyData <= Keys.D9)
            {
                SetTool((EditorTool)((keyData - Keys.D0 + 9) % 10));
                return true;
            }
            if ((keyData & (Keys.Control | Keys.Alt)) == 0 && selected.Count > 0)
            {
                int distance = (keyData & Keys.Shift) == 0 ? 1 : 10;
                switch (keyData & Keys.KeyCode)
                {
                    case Keys.Left: UpdateSelected(annotation => annotation.Move(-distance, 0)); return true;
                    case Keys.Right: UpdateSelected(annotation => annotation.Move(distance, 0)); return true;
                    case Keys.Up: UpdateSelected(annotation => annotation.Move(0, -distance)); return true;
                    case Keys.Down: UpdateSelected(annotation => annotation.Move(0, distance)); return true;
                }
            }
            return base.ProcessCmdKey(ref message, keyData);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && !cleanedUp)
            {
                cleanedUp = true;
                settings.Changed -= RefreshSettings;
                copyFeedback.Dispose();
                toolTip.Dispose();
                if (textEdit != null)
                    textEdit.Dispose();
                EditorDocument disposingDocument = document;
                document = null;
                disposingDocument.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
