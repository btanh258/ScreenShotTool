using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal sealed class DesktopStyle
    {
        internal static readonly DesktopStyle Light = new DesktopStyle(false);
        internal static readonly DesktopStyle Dark = new DesktopStyle(true);
        internal static readonly Color CaptureAccent = Color.FromArgb(255, 177, 91);
        internal static readonly Font Body = new Font("Segoe UI", 9f);
        internal static readonly Font ControlLabel = new Font("Segoe UI", 10f);
        internal static readonly Font Heading = new Font("Segoe UI", 11f, FontStyle.Bold);
        internal static readonly Font DialogTitle = new Font("Segoe UI", 16f, FontStyle.Bold);

        internal readonly bool IsDark;
        internal readonly Color Window, Panel, Input, Stage, Text, Muted, Line, Accent, Selection, SelectionText, Hover;

        private DesktopStyle(bool dark)
        {
            IsDark = dark;
            Window = Tone(dark, 0x282220, 0xfffaf4);
            Panel = Tone(dark, 0x322925, 0xf7eee5);
            Input = Tone(dark, 0x211b19, 0xffffff);
            Stage = Tone(dark, 0x1d1917, 0xe9e0d7);
            Text = Tone(dark, 0xfbf0e8, 0x2c201a);
            Muted = Tone(dark, 0xd0b7a9, 0x644b3f);
            Line = Tone(dark, 0x70594d, 0xd8c5ba);
            Accent = Tone(dark, 0xffb87a, 0x91492c);
            Selection = Tone(dark, 0x613a26, 0xfadbc8);
            SelectionText = Tone(dark, 0xffddc2, 0x652d18);
            Hover = Tone(dark, 0x47382f, 0xf0dfd0);
        }

        internal static DesktopStyle For(bool dark) => dark ? Dark : Light;

        private static Color Tone(bool dark, int darkRgb, int lightRgb)
        {
            return Color.FromArgb(255, Color.FromArgb(dark ? darkRgb : lightRgb));
        }

        internal void ApplyCaption(Form form)
        {
            if (!form.IsHandleCreated || SystemInformation.HighContrast)
                return;
            SetDwm(form.Handle, 20, IsDark ? 1 : 0);
            SetDwm(form.Handle, 33, 2);
            SetDwm(form.Handle, 35, ColorTranslator.ToWin32(Window));
            SetDwm(form.Handle, 36, ColorTranslator.ToWin32(Text));
        }

        private static void SetDwm(IntPtr handle, int attribute, int value)
        {
            DwmSetWindowAttribute(handle, attribute, ref value, sizeof(int));
        }

        [DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr handle, int attribute, ref int value, int size);

        internal static GraphicsPath Rounded(RectangleF bounds, float radius)
        {
            var path = new GraphicsPath();
            float d = Math.Min(radius * 2, Math.Min(bounds.Width, bounds.Height));
            if (d <= 0)
                return path;
            path.AddArc(bounds.Left, bounds.Top, d, d, 180, 90);
            path.AddArc(bounds.Right - d, bounds.Top, d, d, 270, 90);
            path.AddArc(bounds.Right - d, bounds.Bottom - d, d, d, 0, 90);
            path.AddArc(bounds.Left, bounds.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        internal static void RoundMenu(ToolStripDropDown menu)
        {
            using (var path = Rounded(menu.ClientRectangle, menu.DeviceDpi / 12f))
                menu.Region = new Region(path);
        }

    }

    internal class DesktopButton : Button
    {
        internal DesktopIcon Glyph { get; set; }
        internal bool Quiet { get; set; }
        internal bool Emphasized { get; set; }
        private bool hovering, pressing;

        internal DesktopButton()
        {
            FlatStyle = FlatStyle.Flat;
            UseVisualStyleBackColor = false;
            Cursor = Cursors.Hand;
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw | ControlStyles.UserPaint, true);
        }

        internal void Apply(DesktopStyle style, bool emphasized = false)
        {
            Emphasized = emphasized;
            BackColor = emphasized ? style.Selection : (Quiet ? Parent?.BackColor ?? style.Window : style.Input);
            ForeColor = emphasized ? style.SelectionText : style.Text;
            FlatAppearance.BorderColor = emphasized ? style.Accent : style.Line;
            FlatAppearance.MouseOverBackColor = style.Hover;
            FlatAppearance.MouseDownBackColor = style.Selection;
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var graphics = e.Graphics;
            graphics.Clear(Parent?.BackColor ?? BackColor);
            graphics.SmoothingMode = SmoothingMode.AntiAlias;
            using (var path = DesktopStyle.Rounded(new RectangleF(0.5f, 0.5f, Width - 1, Height - 1), DeviceDpi / 16f))
            using (var fill = new SolidBrush(!Enabled ? Parent?.BackColor ?? BackColor :
                pressing ? FlatAppearance.MouseDownBackColor : hovering && !Emphasized ? FlatAppearance.MouseOverBackColor : BackColor))
            {
                graphics.FillPath(fill, path);
                if ((Focused && ShowFocusCues) || (!Quiet && Enabled))
                {
                    using (var pen = new Pen(Focused && ShowFocusCues ? ForeColor : FlatAppearance.BorderColor,
                        Focused && ShowFocusCues ? 2 : Math.Max(1, FlatAppearance.BorderSize)))
                        graphics.DrawPath(pen, path);
                }
            }

            Color ink = Enabled ? ForeColor : SystemColors.GrayText;
            int inset = DeviceDpi / 12;
            bool alignLeft = TextAlign == ContentAlignment.MiddleLeft;
            var label = Rectangle.Inflate(ClientRectangle, -(alignLeft || Text.Length > 4 ? inset : inset / 2), 0);
            const TextFormatFlags textFlags = TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine |
                TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding;
            if (Glyph != DesktopIcon.None)
            {
                int iconWidth = DeviceDpi / 5;
                int gap = DeviceDpi / 19;
                if (Text.Length != 0 && !alignLeft)
                {
                    const TextFormatFlags measure = TextFormatFlags.SingleLine |
                        TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding;
                    int available = Math.Max(1, label.Width - iconWidth - gap);
                    int textWidth = TextRenderer.MeasureText(graphics, Text, Font, new Size(4096, 4096), measure).Width;
                    int extra = Math.Max(0, (available - textWidth - 2) / 2);
                    label.X += extra;
                    label.Width -= extra;
                }
                var slot = Text.Length == 0 ? ClientRectangle : new Rectangle(label.X, label.Y, iconWidth, label.Height);
                DesktopIcons.Draw(graphics, Glyph, slot, ink, DeviceDpi * 18 / 96);
                if (Text.Length == 0)
                    return;
                label.X += iconWidth + gap;
                label.Width -= iconWidth + gap;
                alignLeft = true;
            }
            if (label.Width > 0)
                TextRenderer.DrawText(graphics, Text, Font, label, ink, textFlags |
                    (alignLeft ? TextFormatFlags.Left : TextFormatFlags.HorizontalCenter));
        }

        protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); hovering = true; Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); hovering = pressing = false; Invalidate(); }
        protected override void OnMouseDown(MouseEventArgs e) { base.OnMouseDown(e); pressing = e.Button == MouseButtons.Left; Invalidate(); }
        protected override void OnMouseUp(MouseEventArgs e) { pressing = false; base.OnMouseUp(e); Invalidate(); }
    }

    internal sealed class DesktopToggleButton : DesktopButton
    {
        private DesktopStyle theme = DesktopStyle.Light;
        private bool isChecked;

        internal DesktopToggleButton()
        {
            AccessibleRole = AccessibleRole.CheckButton;
            TextAlign = ContentAlignment.MiddleLeft;
        }

        internal event EventHandler CheckedChanged;

        internal bool Checked
        {
            get => isChecked;
            set
            {
                if (isChecked == value)
                    return;
                isChecked = value;
                ApplyTheme(theme);
                if (IsHandleCreated)
                    AccessibilityNotifyClients(AccessibleEvents.StateChange, -1);
                CheckedChanged?.Invoke(this, EventArgs.Empty);
            }
        }

        internal void ApplyTheme(DesktopStyle style)
        {
            theme = style;
            Apply(style, Checked);
        }

        protected override void OnClick(EventArgs e)
        {
            Checked = !Checked;
            base.OnClick(e);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            int inset = DeviceDpi / 8;
            var label = Rectangle.Inflate(ClientRectangle, -inset, 0);
            TextRenderer.DrawText(e.Graphics, Checked ? "Bật" : "Tắt", Font, label,
                Checked ? theme.SelectionText : theme.Muted,
                TextFormatFlags.Right | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
        }

        protected override AccessibleObject CreateAccessibilityInstance() => new ToggleAccessibleObject(this);

        private sealed class ToggleAccessibleObject : ControlAccessibleObject
        {
            private readonly DesktopToggleButton button;
            internal ToggleAccessibleObject(DesktopToggleButton owner) : base(owner) { button = owner; }
            public override AccessibleStates State => base.State | (button.Checked ? AccessibleStates.Checked : AccessibleStates.None);
            public override string DefaultAction => button.Checked ? "Tắt" : "Bật";
            public override void DoDefaultAction() => button.PerformClick();
        }
    }

    internal sealed class DesktopSlider : TrackBar
    {
        private DesktopStyle theme = DesktopStyle.Light;
        internal bool HueSpectrum { get; set; }
        internal DesktopSlider()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
            ValueChanged += (sender, e) => Invalidate();
        }

        internal void Apply(DesktopStyle style)
        {
            theme = style;
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.Clear(Parent?.BackColor ?? theme.Window);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            GetThumb(Handle, 0x0419, IntPtr.Zero, out NativeRectangle thumb);
            GetThumb(Handle, 0x041A, IntPtr.Zero, out NativeRectangle channel);
            int centerX = (thumb.Left + thumb.Right) / 2;
            float centerY = Height / 2f;
            float scale = DeviceDpi / 96f;
            float radius = 7 * scale;
            if (HueSpectrum && channel.Right > channel.Left)
            {
                using (var gradient = new LinearGradientBrush(new PointF(channel.Left, centerY),
                    new PointF(channel.Right, centerY), Color.Red, Color.Red))
                {
                    gradient.InterpolationColors = new ColorBlend
                    {
                        Colors = new[] { Color.Red, Color.Yellow, Color.Lime, Color.Cyan, Color.Blue, Color.Magenta, Color.Red },
                        Positions = new[] { 0f, 1f / 6, 2f / 6, 0.5f, 4f / 6, 5f / 6, 1f }
                    };
                    using (var spectrum = new Pen(gradient, 5 * scale) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                        g.DrawLine(spectrum, channel.Left, centerY, channel.Right, centerY);
                }
            }
            else
            {
                using (var track = new Pen(theme.Line, 3 * scale) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                using (var fill = new Pen(theme.Accent, 3 * scale) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                {
                    g.DrawLine(track, channel.Left, centerY, channel.Right, centerY);
                    if (centerX > channel.Left)
                        g.DrawLine(fill, channel.Left, centerY, centerX, centerY);
                }
            }
            using (var back = new SolidBrush(theme.Input))
            using (var accent = new SolidBrush(theme.Accent))
            using (var outline = new Pen(Focused ? theme.Accent : theme.Line))
            {
                var face = new RectangleF(centerX - radius, centerY - radius, radius * 2, radius * 2);
                g.FillEllipse(back, face);
                g.DrawEllipse(outline, face);
                face.Inflate(-3 * scale, -3 * scale);
                g.FillEllipse(accent, face);
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct NativeRectangle { public int Left, Top, Right, Bottom; }

        [DllImport("user32.dll", EntryPoint = "SendMessageW")]
        private static extern IntPtr GetThumb(IntPtr handle, int message, IntPtr unused, out NativeRectangle bounds);
    }

    internal sealed class DesktopMenuRenderer : ToolStripProfessionalRenderer
    {
        private readonly DesktopStyle style;

        internal DesktopMenuRenderer(DesktopStyle style) : base(new MenuColors(style))
        {
            this.style = style;
            RoundedEdges = false;
        }

        protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e)
        {
            var item = e.Item as ToolStripMenuItem;
            if (e.Item.Selected || (item != null && item.HasDropDownItems && item.DropDown.Visible))
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                using (var path = DesktopStyle.Rounded(new RectangleF(3, 1, e.Item.Width - 6, e.Item.Height - 2), 5))
                using (var fill = new SolidBrush(style.Hover))
                    e.Graphics.FillPath(fill, path);
            }
            if (item != null && item.CheckState == CheckState.Unchecked && item.Tag is DesktopIcon glyph)
                DesktopIcons.Draw(e.Graphics, glyph, IconSlot(e.Item),
                    item.Enabled ? style.Accent : style.Muted, e.ToolStrip.DeviceDpi * 17 / 96);
        }

        protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e)
        {
            var bounds = e.ToolStrip.ClientRectangle;
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            using (var path = DesktopStyle.Rounded(new RectangleF(0.5f, 0.5f, bounds.Width - 1, bounds.Height - 1),
                e.ToolStrip.DeviceDpi / 12f))
            using (var pen = new Pen(style.Line))
                e.Graphics.DrawPath(pen, path);
        }

        protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
        {
            var bounds = new Rectangle(e.TextRectangle.X, 0, e.TextRectangle.Width, e.Item.Height);
            var flags = (e.TextFormat & ~TextFormatFlags.Bottom) |
                TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine;
            TextRenderer.DrawText(e.Graphics, e.Text, e.TextFont, bounds, e.Item.Enabled ? style.Text : style.Muted, flags);
        }

        protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e)
        {
            if (e.Direction == ArrowDirection.Right)
            {
                var bounds = new Rectangle(e.ArrowRectangle.X, 0, e.ArrowRectangle.Width, e.Item.Height);
                DesktopIcons.Draw(e.Graphics, DesktopIcon.Chevron, bounds, style.Muted,
                    e.Item.Owner.DeviceDpi / 7);
                return;
            }
            e.ArrowColor = style.Muted;
            base.OnRenderArrow(e);
        }

        protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e)
        {
            var item = e.Item as ToolStripMenuItem;
            DesktopIcons.Draw(e.Graphics, item?.CheckState == CheckState.Indeterminate ? DesktopIcon.Dash : DesktopIcon.Check,
                IconSlot(e.Item), style.Accent, e.ToolStrip.DeviceDpi * 17 / 96);
        }

        private static Rectangle IconSlot(ToolStripItem item) =>
            new Rectangle(item.Owner.DeviceDpi / 24, 0, item.Owner.DeviceDpi / 5, item.Height);

        private sealed class MenuColors : ProfessionalColorTable
        {
            private readonly DesktopStyle style;
            internal MenuColors(DesktopStyle style) { this.style = style; UseSystemColors = false; }
            public override Color ToolStripDropDownBackground => style.Window;
            public override Color ImageMarginGradientBegin => style.Window;
            public override Color ImageMarginGradientMiddle => style.Window;
            public override Color ImageMarginGradientEnd => style.Window;
            public override Color MenuBorder => style.Line;
            public override Color SeparatorDark => style.Line;
            public override Color SeparatorLight => style.Window;
        }
    }
}
