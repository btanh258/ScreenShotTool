using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal class DesktopField : UserControl
    {
        private const int CornerRadius = 7;
        protected DesktopStyle Theme { get; private set; } = DesktopStyle.Light;
        internal TextBox Input { get; } = new TextBox { BorderStyle = BorderStyle.None };
        internal DesktopIcon Glyph { get; set; }

        internal DesktopField()
        {
            Height = 38;
            TabStop = false;
            Font = DesktopStyle.ControlLabel;
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            Input.Enter += (sender, args) => Invalidate();
            Input.Leave += (sender, args) => Invalidate();
            Controls.Add(Input);
            ApplyTheme(Theme);
        }

        internal void ApplyTheme(DesktopStyle style)
        {
            Theme = style;
            BackColor = style.Input;
            Input.BackColor = style.Input;
            Input.ForeColor = style.Text;
            Invalidate();
        }

        protected int ScalePixels(int value) => (int)Math.Round(value * DeviceDpi / 96f);

        protected virtual Rectangle InputArea()
        {
            int left = ScalePixels(Glyph == DesktopIcon.None ? 11 : 37);
            int right = ScalePixels(11);
            return new Rectangle(left, 0, Math.Max(1, Width - left - right), Height);
        }

        protected override void OnLayout(LayoutEventArgs e)
        {
            base.OnLayout(e);
            if (Input == null)
                return;
            var area = InputArea();
            int height = Input.PreferredHeight;
            Input.SetBounds(area.Left, area.Top + Math.Max(0, (area.Height - height) / 2), area.Width, height);
        }

        protected override void OnFontChanged(EventArgs e)
        {
            base.OnFontChanged(e);
            PerformLayout();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.Clear(Parent?.BackColor ?? Theme.Window);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (var shape = DesktopStyle.Rounded(new RectangleF(0.5f, 0.5f, Width - 1, Height - 1), ScalePixels(CornerRadius)))
            using (var fill = new SolidBrush(Theme.Input))
            using (var border = new Pen(Input.Focused ? Theme.Accent : Theme.Line, Input.Focused ? 2 : 1))
            {
                g.FillPath(fill, shape);
                g.DrawPath(border, shape);
            }
            if (Glyph != DesktopIcon.None)
                DesktopIcons.Draw(g, Glyph, new Rectangle(ScalePixels(9), 0, ScalePixels(20), Height),
                    Input.Focused ? Theme.Accent : Theme.Muted, ScalePixels(17));
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button == MouseButtons.Left)
                Input.Focus();
        }
    }

    internal sealed class DesktopNumberField : DesktopField
    {
        private readonly int minimum, maximum;
        private readonly DesktopButton decrease, increase;
        private int value;
        private bool settingText;

        internal DesktopNumberField(int min, int max, string label)
        {
            minimum = min;
            maximum = max;
            Input.TextAlign = HorizontalAlignment.Center;
            Input.AccessibleName = label;
            Input.MaxLength = 4;
            decrease = StepButton(DesktopIcon.Dash, "Giảm " + label.ToLowerInvariant(), -1);
            increase = StepButton(DesktopIcon.Add, "Tăng " + label.ToLowerInvariant(), 1);
            Controls.Add(decrease);
            Controls.Add(increase);
            Input.TextChanged += (sender, e) =>
            {
                if (!settingText && ReadNumber(out int entered) && entered >= minimum && entered <= maximum)
                    SetValue(entered, false);
            };
            Input.KeyDown += (sender, e) =>
            {
                if (e.Modifiers == Keys.None && HandleInputKey(e.KeyCode))
                    e.SuppressKeyPress = true;
            };
            Input.Leave += (sender, e) => CommitInput();
            SetValue(min, true);
        }

        internal event EventHandler ValueChanged;

        internal int Value
        {
            get => value;
            set
            {
                if (this.value != value)
                    SetValue(value, true);
            }
        }

        internal new void ApplyTheme(DesktopStyle style)
        {
            base.ApplyTheme(style);
            decrease.Apply(style);
            increase.Apply(style);
        }

        private DesktopButton StepButton(DesktopIcon icon, string name, int step)
        {
            var button = new DesktopButton { Glyph = icon, Quiet = true, AccessibleName = name };
            button.Click += (sender, e) => SetValue(value + step, true);
            return button;
        }

        protected override Rectangle InputArea()
        {
            int side = ScalePixels(34);
            return new Rectangle(side, 0, Math.Max(1, Width - 2 * side), Height);
        }

        protected override void OnLayout(LayoutEventArgs e)
        {
            base.OnLayout(e);
            if (decrease == null || increase == null)
                return;
            int width = ScalePixels(30);
            int inset = ScalePixels(3);
            decrease.SetBounds(inset, inset, width, Math.Max(1, Height - 2 * inset));
            increase.SetBounds(Width - width - inset, inset, width, decrease.Height);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            var area = InputArea();
            int inset = ScalePixels(10);
            using (var border = new Pen(Theme.Line))
            {
                e.Graphics.DrawLine(border, area.Left - 1, inset, area.Left - 1, Height - inset);
                e.Graphics.DrawLine(border, area.Right, inset, area.Right, Height - inset);
            }
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            return (Input.Focused && HandleInputKey(keyData)) || base.ProcessCmdKey(ref msg, keyData);
        }

        protected override void OnMouseWheel(MouseEventArgs e)
        {
            base.OnMouseWheel(e);
            if (e.Delta != 0)
                SetValue(value + Math.Sign(e.Delta), true);
        }

        private bool HandleInputKey(Keys key)
        {
            switch (key)
            {
                case Keys.Up: SetValue(value + 1, true); return true;
                case Keys.Down: SetValue(value - 1, true); return true;
                case Keys.Enter: CommitInput(); return true;
                case Keys.Escape:
                    if (Input.Text == NumberText)
                        return false;
                    SetValue(value, true);
                    return true;
                default: return false;
            }
        }

        private string NumberText => value.ToString(CultureInfo.InvariantCulture);
        private bool ReadNumber(out int number) => int.TryParse(Input.Text, NumberStyles.Integer, CultureInfo.InvariantCulture, out number);
        private void CommitInput() => SetValue(ReadNumber(out int number) ? number : value, true);

        private void SetValue(int proposed, bool normalizeText)
        {
            int bounded = Math.Max(minimum, Math.Min(maximum, proposed));
            bool changed = value != bounded;
            value = bounded;
            if (normalizeText && Input.Text != NumberText)
            {
                settingText = true;
                Input.Text = NumberText;
                settingText = false;
            }
            decrease.Enabled = value > minimum;
            increase.Enabled = value < maximum;
            if (changed)
                ValueChanged?.Invoke(this, EventArgs.Empty);
        }
    }
}
