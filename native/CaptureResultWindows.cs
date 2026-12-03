using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal sealed class CaptureToast : Form
    {
        private const int Lifetime = 6000;
        private readonly Bitmap image;
        private readonly Timer timer;
        private readonly Stopwatch clock = new Stopwatch();
        private readonly Panel progress;
        private readonly Color accent;
        private long elapsed;

        internal CaptureToast(Bitmap image, bool dark, bool copied, int pngSize, Action<Bitmap> onEdit)
        {
            this.image = image;
            accent = dark ? Color.FromArgb(255, 184, 108) : Color.FromArgb(141, 67, 25);
            var background = dark ? Color.FromArgb(39, 32, 29) : Color.FromArgb(254, 248, 239);
            var surface = dark ? Color.FromArgb(67, 53, 45) : Color.FromArgb(238, 224, 207);
            var foreground = dark ? Color.FromArgb(255, 242, 226) : Color.FromArgb(54, 36, 24);
            var subdued = dark ? Color.FromArgb(226, 197, 172) : Color.FromArgb(108, 73, 49);

            Text = "Kết quả chụp màn hình";
            BackColor = background;
            ForeColor = foreground;
            ClientSize = new Size(444, 122);
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            AutoScaleDimensions = new SizeF(96, 96);
            AutoScaleMode = AutoScaleMode.Dpi;

            Controls.Add(new Panel { BackColor = accent, Dock = DockStyle.Left, Width = 5 });
            var preview = new PictureBox
            {
                Image = image,
                SizeMode = PictureBoxSizeMode.Zoom,
                BackColor = surface,
                Bounds = new Rectangle(18, 18, 90, 86),
                Cursor = Cursors.Hand,
                AccessibleName = "Mở ảnh vừa chụp"
            };
            preview.Click += delegate { OpenInEditor(onEdit); };
            Controls.Add(preview);

            Controls.Add(new Label
            {
                Text = "Đã chụp màn hình",
                Bounds = new Rectangle(122, 13, 274, 25),
                TextAlign = ContentAlignment.MiddleLeft
            });
            var clipboardStatus = copied ? "Đã sao chép" : "Clipboard không khả dụng";
            var dimensions = image.Width + " × " + image.Height;
            var size = pngSize > 0 ? " · " + Math.Max(1, (pngSize + 512) / 1024) + " KB" : "";
            Controls.Add(new Label
            {
                Text = clipboardStatus + " · " + dimensions + size,
                Bounds = new Rectangle(122, 39, 294, 21),
                ForeColor = subdued,
                TextAlign = ContentAlignment.MiddleLeft,
                AutoEllipsis = true
            });

            var open = ActionButton("Mở chỉnh sửa", 122, 72, 124, accent,
                dark ? Color.FromArgb(52, 31, 16) : Color.White);
            open.Click += delegate { OpenInEditor(onEdit); };
            Controls.Add(open);

            var pin = ActionButton("Ghim", 254, 72, 65, surface, foreground);
            pin.Click += delegate
            {
                var result = (Bitmap)image.Clone();
                Close();
                CaptureService.Pin(result);
            };
            Controls.Add(pin);

            var close = ActionButton("×", 402, 10, 28, background, foreground);
            close.AccessibleName = "Đóng thông báo";
            close.Click += delegate { Close(); };
            Controls.Add(close);

            progress = new Panel
            {
                BackColor = accent,
                Bounds = new Rectangle(5, ClientSize.Height - 3, ClientSize.Width - 5, 3),
                Anchor = AnchorStyles.Left | AnchorStyles.Right | AnchorStyles.Bottom
            };
            Controls.Add(progress);
            timer = new Timer { Interval = 40 };
            timer.Tick += Tick;
        }

        protected override bool ShowWithoutActivation { get { return true; } }

        internal void Present()
        {
            var work = Screen.FromPoint(Cursor.Position).WorkingArea;
            Location = new Point(Math.Max(work.Left, work.Right - Width - 16),
                Math.Max(work.Top, work.Bottom - Height - 16));
            Show();
            Location = new Point(Math.Max(work.Left, work.Right - Width - 16),
                Math.Max(work.Top, work.Bottom - Height - 16));
            clock.Start();
            timer.Start();
        }

        private static Button ActionButton(string caption, int x, int y, int width, Color fill, Color label)
        {
            var button = new Button
            {
                Text = caption,
                Bounds = new Rectangle(x, y, width, 30),
                FlatStyle = FlatStyle.Flat,
                BackColor = fill,
                ForeColor = label,
                UseVisualStyleBackColor = false,
                Cursor = Cursors.Hand
            };
            button.FlatAppearance.BorderSize = 0;
            return button;
        }

        private void OpenInEditor(Action<Bitmap> onEdit)
        {
            if (onEdit == null)
            {
                Close();
                return;
            }
            var result = (Bitmap)image.Clone();
            Close();
            onEdit(result);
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
                progress.Width = (int)((ClientSize.Width - progress.Left) * (Lifetime - elapsed) / Lifetime);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && timer != null)
                timer.Dispose();
            base.Dispose(disposing);
            if (disposing && image != null)
                image.Dispose();
        }
    }

    internal sealed class PinnedCapture : Form
    {
        private const int Border = 2;
        private readonly Bitmap image;
        private Point? dragOffset;

        internal PinnedCapture(Bitmap image)
        {
            this.image = image;
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Cursor = Cursors.SizeAll;
            Text = "Ảnh đã ghim";
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.UserPaint | ControlStyles.StandardClick | ControlStyles.StandardDoubleClick, true);

            var pointer = Cursor.Position;
            var work = Screen.FromPoint(pointer).WorkingArea;
            double scale = Math.Min(1.0, Math.Min((work.Width - Border * 2) / (double)image.Width,
                (work.Height - Border * 2) / (double)image.Height));
            ClientSize = new Size(Math.Max(1, (int)(image.Width * scale)) + Border * 2,
                Math.Max(1, (int)(image.Height * scale)) + Border * 2);
            Location = new Point(Math.Max(work.Left, Math.Min(work.Right - Width, pointer.X + 24)),
                Math.Max(work.Top, Math.Min(work.Bottom - Height, pointer.Y + 24)));
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            e.Graphics.Clear(Color.FromArgb(255, 177, 91));
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var picture = Rectangle.Inflate(ClientRectangle, -Border, -Border);
            e.Graphics.FillRectangle(Brushes.White, picture);
            if (picture.Size == image.Size)
                e.Graphics.DrawImageUnscaled(image, picture.Location);
            else
            {
                e.Graphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
                e.Graphics.DrawImage(image, picture);
            }
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button == MouseButtons.Left)
            {
                dragOffset = e.Location;
                Capture = true;
            }
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (!dragOffset.HasValue)
                return;
            var pointer = Cursor.Position;
            Location = new Point(pointer.X - dragOffset.Value.X, pointer.Y - dragOffset.Value.Y);
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            dragOffset = null;
            Capture = false;
            if (e.Button == MouseButtons.Right)
                Close();
        }

        protected override void OnMouseDoubleClick(MouseEventArgs e)
        {
            base.OnMouseDoubleClick(e);
            if (e.Button == MouseButtons.Left)
                Close();
        }

        protected override void OnMouseWheel(MouseEventArgs e)
        {
            base.OnMouseWheel(e);
            Opacity = Math.Max(0.25, Math.Min(1.0, Opacity + Math.Sign(e.Delta) * 0.08));
        }

        protected override bool ProcessCmdKey(ref Message message, Keys keyData)
        {
            if (keyData != Keys.Escape)
                return base.ProcessCmdKey(ref message, keyData);
            Close();
            return true;
        }

        protected override void Dispose(bool disposing)
        {
            base.Dispose(disposing);
            if (disposing && image != null)
                image.Dispose();
        }
    }
}
