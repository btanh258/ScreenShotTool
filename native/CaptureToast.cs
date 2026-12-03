using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal sealed class CaptureToast : Form
    {
        private const int Lifetime = 6000;
        private const int CardWidth = 384;
        private const int CardHeight = 128;
        private const int CornerRadius = 12;
        private readonly Bitmap image;
        private readonly ToastButton card;
        private readonly DesktopButton pin;
        private readonly Timer timer;
        private readonly Stopwatch clock = new Stopwatch();
        private Font pinFont;
        private long elapsed;

        internal CaptureToast(Bitmap image, bool dark, bool copied, int pngSize, Action<Bitmap> onEdit)
        {
            this.image = image;
            var theme = DesktopStyle.For(dark);
            Text = "Kết quả chụp màn hình";
            AccessibleName = Text;
            BackColor = theme.Window;
            FormBorderStyle = FormBorderStyle.None;
            AutoScaleMode = AutoScaleMode.None;
            ClientSize = new Size(CardWidth, CardHeight);
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            ShowInTaskbar = false;

            card = new ToastButton(image, dark, copied, pngSize) { Dock = DockStyle.Fill, TabIndex = 0 };
            card.Click += delegate { OpenCapture(onEdit); };
            Controls.Add(card);
            AcceptButton = card;

            pin = new DesktopButton
            {
                Text = "Ghim",
                AccessibleName = "Ghim ảnh lên màn hình",
                Cursor = Cursors.Hand,
                Glyph = DesktopIcon.Pin,
                TabIndex = 1
            };
            pin.Apply(theme, true);
            pin.Click += delegate { OpenCapture(bitmap => CaptureService.Pin(bitmap, dark)); };
            Controls.Add(pin);
            pin.BringToFront();

            timer = new Timer { Interval = 40 };
            timer.Tick += Tick;
        }

        private void OpenCapture(Action<Bitmap> action)
        {
            var result = action == null ? null : (Bitmap)image.Clone();
            Close();
            action?.Invoke(result);
        }

        protected override bool ShowWithoutActivation => true;

        internal void Present()
        {
            var work = Screen.FromPoint(Cursor.Position).WorkingArea;
            Location = new Point(work.Left, work.Top);
            _ = Handle;
            PositionAtCorner(work);
            Show();
            clock.Start();
            timer.Start();
        }

        private void PositionAtCorner(Rectangle work)
        {
            float scale = DeviceDpi / 96f;
            int margin = (int)Math.Round(16 * scale);
            ClientSize = new Size((int)Math.Round(CardWidth * scale), (int)Math.Round(CardHeight * scale));
            Location = new Point(Math.Max(work.Left, work.Right - Width - margin),
                Math.Max(work.Top, work.Bottom - Height - margin));
            using (var clip = DesktopStyle.Rounded(ClientRectangle, CornerRadius * scale))
                Region = new Region(clip);
            pin.Bounds = Rectangle.Round(new RectangleF(298 * scale, 62 * scale, 70 * scale, 34 * scale));
            using (var clip = DesktopStyle.Rounded(pin.ClientRectangle, 7 * scale))
                pin.Region = new Region(clip);
            Font previousFont = pinFont;
            pinFont = new Font("Segoe UI", 12 * scale, FontStyle.Bold, GraphicsUnit.Pixel);
            pin.Font = pinFont;
            previousFont?.Dispose();
            card.Invalidate();
        }

        protected override void OnDpiChanged(DpiChangedEventArgs e)
        {
            e.Cancel = true;
            base.OnDpiChanged(e);
            if (pin != null)
                PositionAtCorner(Screen.FromRectangle(e.SuggestedRectangle).WorkingArea);
        }

        protected override bool ProcessCmdKey(ref Message message, Keys keyData)
        {
            if (keyData != Keys.Escape)
                return base.ProcessCmdKey(ref message, keyData);
            Close();
            return true;
        }

        private void Tick(object sender, EventArgs e)
        {
            if (!Bounds.Contains(Cursor.Position))
                elapsed += clock.ElapsedMilliseconds;
            clock.Restart();
            if (elapsed >= Lifetime)
                Close();
            else
                card.LifeRemaining = (Lifetime - elapsed) / (float)Lifetime;
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
                timer?.Dispose();
            base.Dispose(disposing);
            if (disposing)
            {
                pinFont?.Dispose();
                image?.Dispose();
            }
        }

        private sealed class ToastButton : Button
        {
            private static readonly Rectangle PreviewBounds = new Rectangle(16, 43, 79, 62);
            private const int ProgressTop = 118;
            private readonly Bitmap image;
            private readonly Font bodyFont = new Font("Segoe UI", 12, FontStyle.Regular, GraphicsUnit.Pixel);
            private readonly Font titleFont = new Font("Segoe UI", 16, FontStyle.Bold, GraphicsUnit.Pixel);
            private readonly Color background, hover, pressed, foreground, muted, border, accent, thumbnail;
            private readonly string clipboard, details;
            private bool hovering, pressing;
            private float lifeRemaining = 1;

            internal ToastButton(Bitmap image, bool dark, bool copied, int pngSize)
            {
                this.image = image;
                var theme = DesktopStyle.For(dark);
                background = theme.Window;
                hover = theme.Hover;
                pressed = theme.Panel;
                foreground = theme.Text;
                muted = theme.Muted;
                border = theme.Line;
                accent = theme.Accent;
                thumbnail = theme.Panel;
                clipboard = copied ? "Đã sao chép vào clipboard" : "Clipboard không khả dụng";
                details = image.Width + " × " + image.Height + " px";
                if (pngSize > 0)
                    details += "  ·  " + Math.Max(1, (pngSize + 512L) / 1024) + " KB";

                AccessibleName = "Mở trình chỉnh sửa ảnh vừa chụp";
                AccessibleDescription = clipboard + ". " + details;
                Cursor = Cursors.Hand;
                FlatStyle = FlatStyle.Flat;
                SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                    ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            }

            internal float LifeRemaining
            {
                set
                {
                    if (lifeRemaining == value)
                        return;
                    lifeRemaining = value;
                    float scale = Height / (float)CardHeight;
                    int y = (int)Math.Floor((ProgressTop - 1) * scale);
                    Invalidate(new Rectangle(0, y, Width, Math.Max(0, Height - y)));
                }
            }

            protected override void OnPaintBackground(PaintEventArgs e) { }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                var state = g.Save();
                g.ScaleTransform(Width / (float)CardWidth, Height / (float)CardHeight);
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;

                using (var fill = new SolidBrush(pressing ? pressed : hovering ? hover : background))
                    g.FillRectangle(fill, 0, 0, CardWidth, CardHeight);
                using (var outline = DesktopStyle.Rounded(new RectangleF(0.5f, 0.5f, CardWidth - 1, CardHeight - 1), CornerRadius))
                using (var pen = new Pen(Focused && ShowFocusCues ? accent : border, Focused && ShowFocusCues ? 2 : 1))
                    g.DrawPath(pen, outline);

                if (g.VisibleClipBounds.Top < ProgressTop - 1)
                {
                    g.DrawIcon(DesktopIcons.SmallAppIcon, new Rectangle(16, 13, 16, 16));
                    DrawText(g, "ScreenShotTool", bodyFont, muted, new RectangleF(40, 13, 210, 18));
                    DrawText(g, "Chỉnh sửa", bodyFont, accent, new RectangleF(298, 13, 63, 18));
                    DrawPreview(g);
                    DrawText(g, "Đã chụp màn hình", titleFont, foreground, new RectangleF(109, 42, 223, 23));
                    DrawText(g, clipboard, bodyFont, muted, new RectangleF(109, 67, 180, 18));
                    DrawText(g, details, bodyFont, muted, new RectangleF(109, 87, 180, 18));
                    DesktopIcons.Draw(g, DesktopIcon.Chevron, new Rectangle(356, 12, 18, 18), accent, 17);
                }

                using (var fill = new SolidBrush(thumbnail))
                    g.FillRectangle(fill, 16, ProgressTop, CardWidth - 32, 2);
                using (var fill = new SolidBrush(accent))
                    g.FillRectangle(fill, 16, ProgressTop, (CardWidth - 32) * lifeRemaining, 2);
                g.Restore(state);
            }

            private void DrawPreview(Graphics g)
            {
                using (var clip = DesktopStyle.Rounded(PreviewBounds, 7))
                using (var fill = new SolidBrush(thumbnail))
                {
                    g.FillPath(fill, clip);
                    float scale = Math.Min(PreviewBounds.Width / (float)image.Width, PreviewBounds.Height / (float)image.Height);
                    float width = image.Width * scale, height = image.Height * scale;
                    var target = new RectangleF(PreviewBounds.Left + (PreviewBounds.Width - width) / 2,
                        PreviewBounds.Top + (PreviewBounds.Height - height) / 2, width, height);
                    var state = g.Save();
                    g.SetClip(clip, CombineMode.Intersect);
                    g.DrawImage(image, target);
                    g.Restore(state);
                }
            }

            private static void DrawText(Graphics g, string text, Font font, Color color, RectangleF bounds)
            {
                using (var brush = new SolidBrush(color))
                using (var format = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap })
                    g.DrawString(text, font, brush, bounds, format);
            }

            protected override void OnMouseEnter(EventArgs e)
            {
                base.OnMouseEnter(e);
                hovering = true;
                Invalidate();
            }

            protected override void OnMouseLeave(EventArgs e)
            {
                base.OnMouseLeave(e);
                hovering = false;
                pressing = false;
                Invalidate();
            }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                base.OnMouseDown(e);
                pressing = e.Button == MouseButtons.Left;
                Invalidate();
            }

            protected override void OnMouseUp(MouseEventArgs e)
            {
                pressing = false;
                Invalidate();
                base.OnMouseUp(e);
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing)
                {
                    bodyFont.Dispose();
                    titleFont.Dispose();
                }
                base.Dispose(disposing);
            }
        }
    }
}
