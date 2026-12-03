using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal sealed class PinnedCapture : Form
    {
        private const int Border = 5;
        private readonly Bitmap image;
        private readonly DesktopStyle theme;
        private Point? dragOffset;

        internal PinnedCapture(Bitmap image, bool dark = false)
        {
            this.image = image;
            theme = DesktopStyle.For(dark);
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
            using (var path = DesktopStyle.Rounded(ClientRectangle, 8))
                Region = new Region(path);
            Location = new Point(Math.Max(work.Left, Math.Min(work.Right - Width, pointer.X + 24)),
                Math.Max(work.Top, Math.Min(work.Bottom - Height, pointer.Y + 24)));
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            e.Graphics.Clear(theme.Panel);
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
            using (var outline = new Pen(theme.Accent))
            using (var silhouette = DesktopStyle.Rounded(new RectangleF(0.5f, 0.5f, Width - 1, Height - 1), 8))
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                e.Graphics.DrawPath(outline, silhouette);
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
