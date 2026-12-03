using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal sealed class CaptureOverlay : Form
    {
        private const int MinimumSelection = 10;
        private const int DragThreshold = 5;
        private const int LensRadius = 10;
        private const int LensZoom = 6;
        private const int LensSize = 2 * LensRadius * LensZoom;
        private const int LensCaptionHeight = 24;
        private const int LensCardWidth = LensSize + 40;

        private readonly Bitmap screenshot;
        private readonly Rectangle desktop;
        private readonly List<Rectangle> windows;
        private readonly Rectangle[] monitors;
        private readonly Func<Point> cursorPosition;
        private readonly Action<Bitmap> publish;
        private readonly Color accent;
        private readonly DesktopStyle theme;
        private readonly Timer focusKeys;
        private List<Rectangle> uiTargets = new List<Rectangle>();
        private Point pointer;
        private Point dragPoint;
        private Point? anchor;
        private Rectangle clickedTarget;
        private bool hasDragged;
        private bool keyboardWasDown;

        internal CaptureOverlay(Bitmap screenshot, Rectangle desktop, List<Rectangle> windows,
            bool dark, Action<Bitmap> publish, Rectangle[] physicalMonitors = null, Func<Point> readCursor = null)
        {
            this.screenshot = screenshot;
            this.desktop = desktop;
            this.windows = windows;
            this.publish = publish;
            cursorPosition = readCursor ?? (() => Cursor.Position);
            Rectangle[] screenBounds = physicalMonitors ??
                Array.ConvertAll(Screen.AllScreens, screen => screen.Bounds);
            monitors = Array.ConvertAll(screenBounds, bounds =>
            {
                bounds = Rectangle.Intersect(bounds, desktop);
                bounds.Offset(-desktop.X, -desktop.Y);
                return bounds;
            });
            theme = DesktopStyle.For(dark);
            accent = DesktopStyle.CaptureAccent;
            Font = DesktopStyle.Body;
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Bounds = desktop;
            Cursor = Cursors.Cross;
            Text = "Chụp màn hình";
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.UserPaint, true);
            focusKeys = new Timer { Interval = 25 };
            focusKeys.Tick += CheckUnfocusedKeys;
        }

        protected override async void OnShown(EventArgs e)
        {
            base.OnShown(e);
            SetPhysicalBounds();
            TrackPointer(ClientPoint(cursorPosition()));
            focusKeys.Start();
            try
            {
                var samples = CaptureSmartTargets.Sample(screenshot);
                var candidates = await Task.Run(() => samples.Find());
                if (IsDisposed)
                    return;
                uiTargets = candidates;
                Invalidate();
            }
            catch (Exception exception)
            {
                Trace.TraceWarning("Capture could not find visual UI bounds: {0}", exception);
            }
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            SetPhysicalBounds();
        }

        private void SetPhysicalBounds()
        {
            // WinForms constrains ordinary form bounds to the host's maximum track size.
            // This borderless window must cover the whole physical framebuffer, including negative coordinates.
            const uint preserveStackingAndFocus = 0x0004 | 0x0010;
            const uint skipWindowPosChanging = 0x0400;
            if (!SetWindowPos(Handle, IntPtr.Zero, desktop.X, desktop.Y, desktop.Width, desktop.Height,
                preserveStackingAndFocus | skipWindowPosChanging))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool SetWindowPos(IntPtr window, IntPtr insertAfter,
            int x, int y, int width, int height, uint flags);

        private void CheckUnfocusedKeys(object sender, EventArgs e)
        {
            var key = CaptureNative.IsKeyDown(Keys.Escape) ? Keys.Escape :
                CaptureNative.IsKeyDown(Keys.Enter) ? Keys.Enter :
                CaptureNative.IsKeyDown(Keys.Space) ? Keys.Space : Keys.None;
            bool keyboardDown = key != Keys.None;
            bool invoke = !ContainsFocus && keyboardDown && !keyboardWasDown;
            keyboardWasDown = keyboardDown;
            if (invoke)
                HandleKey(key);
        }

        protected override bool ProcessCmdKey(ref Message message, Keys keyData)
        {
            return HandleKey(keyData & Keys.KeyCode) || base.ProcessCmdKey(ref message, keyData);
        }

        protected override void OnDpiChanged(DpiChangedEventArgs e)
        {
            e.Cancel = true;
            base.OnDpiChanged(e);
        }

        private bool HandleKey(Keys key)
        {
            switch (key)
            {
                case Keys.Escape:
                    Close();
                    return true;
                case Keys.Enter:
                    Finish(new Rectangle(Point.Empty, screenshot.Size));
                    return true;
                case Keys.Space:
                    TrackPointer(ClientPoint(cursorPosition()));
                    var window = WindowAt(pointer);
                    Finish(window.IsEmpty ? new Rectangle(Point.Empty, screenshot.Size) : window);
                    return true;
                default:
                    return false;
            }
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            TrackPointer(e.Location);
        }

        private void TrackPointer(Point location)
        {
            pointer = new Point(Math.Max(0, Math.Min(screenshot.Width - 1, location.X)),
                Math.Max(0, Math.Min(screenshot.Height - 1, location.Y)));
            dragPoint = new Point(Math.Max(0, Math.Min(screenshot.Width, location.X)),
                Math.Max(0, Math.Min(screenshot.Height, location.Y)));
            if (anchor.HasValue)
                hasDragged |= Math.Abs(location.X - anchor.Value.X) + Math.Abs(location.Y - anchor.Value.Y) > DragThreshold;
            Invalidate();
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button != MouseButtons.Left)
                return;
            TrackPointer(e.Location);
            clickedTarget = SnapTarget(pointer);
            anchor = pointer;
            hasDragged = false;
            Capture = true;
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (e.Button != MouseButtons.Left || !anchor.HasValue)
                return;
            TrackPointer(e.Location);
            Capture = false;
            var selected = Selection;
            bool chosen = hasDragged || !clickedTarget.IsEmpty;
            anchor = null;
            hasDragged = false;
            if (chosen)
                Finish(selected);
        }

        private Rectangle Selection
        {
            get
            {
                if (!anchor.HasValue)
                    return SnapTarget(pointer);
                if (!hasDragged)
                    return clickedTarget;
                var start = anchor.Value;
                return Rectangle.FromLTRB(Math.Min(start.X, dragPoint.X), Math.Min(start.Y, dragPoint.Y),
                    Math.Max(start.X, dragPoint.X), Math.Max(start.Y, dragPoint.Y));
            }
        }

        private Rectangle WindowAt(Point location)
        {
            foreach (var candidate in windows)
            {
                if (candidate.Contains(location))
                    return candidate;
            }
            return Rectangle.Empty;
        }

        private Rectangle SnapTarget(Point location)
        {
            var best = WindowAt(location);
            long area = best.IsEmpty ? long.MaxValue : (long)best.Width * best.Height;
            foreach (var candidate in uiTargets)
            {
                var candidateArea = (long)candidate.Width * candidate.Height;
                if (candidateArea < area && candidate.Contains(location))
                {
                    best = candidate;
                    area = candidateArea;
                }
            }
            return best;
        }

        private Rectangle PointerMonitor()
        {
            Rectangle nearest = Rectangle.Empty;
            long shortestDistance = long.MaxValue;
            foreach (Rectangle monitor in monitors)
            {
                if (monitor.Width == 0 || monitor.Height == 0)
                    continue;
                if (monitor.Contains(pointer))
                    return monitor;

                // The frozen image can include gaps between staggered monitors.
                int dx = Math.Max(0, Math.Max(monitor.Left - pointer.X, pointer.X - monitor.Right + 1));
                int dy = Math.Max(0, Math.Max(monitor.Top - pointer.Y, pointer.Y - monitor.Bottom + 1));
                long distance = (long)dx * dx + (long)dy * dy;
                if (distance < shortestDistance)
                {
                    nearest = monitor;
                    shortestDistance = distance;
                }
            }
            return nearest;
        }

        private void Finish(Rectangle selected)
        {
            selected = Rectangle.Intersect(selected, new Rectangle(Point.Empty, screenshot.Size));
            if (selected.Width < MinimumSelection || selected.Height < MinimumSelection)
            {
                Close();
                return;
            }

            Bitmap result;
            try
            {
                result = screenshot.Clone(selected, PixelFormat.Format32bppRgb);
            }
            catch (Exception exception)
            {
                Close();
                Trace.TraceError("Could not crop the capture: {0}", exception);
                DesktopMessage.ShowWithTheme(theme, "Không thể chụp vùng đã chọn", exception.Message);
                return;
            }

            Close();
            publish(result);
        }

        protected override void OnPaintBackground(PaintEventArgs e) { }

        protected override void OnPaint(PaintEventArgs e)
        {
            var graphics = e.Graphics;
            var clip = Rectangle.Intersect(e.ClipRectangle, new Rectangle(Point.Empty, screenshot.Size));
            if (clip.IsEmpty)
                return;

            graphics.DrawImage(screenshot, clip, clip, GraphicsUnit.Pixel);
            var selection = Selection;
            DrawScrim(graphics, selection);
            var monitor = PointerMonitor();
            if (!monitor.IsEmpty)
            {
                DrawCrosshairs(graphics, ClientRectangle);
                if (!selection.IsEmpty)
                    DrawSelection(graphics, selection, monitor);
                if (!anchor.HasValue)
                    DrawHint(graphics, monitor);
                DrawMagnifier(graphics, monitor);
            }
        }

        private void DrawScrim(Graphics graphics, Rectangle selection)
        {
            using (var scrim = new SolidBrush(Color.FromArgb(hasDragged ? 209 : 153, Color.Black)))
            {
                if (selection.Width < 1 || selection.Height < 1)
                {
                    graphics.FillRectangle(scrim, ClientRectangle);
                    return;
                }

                graphics.FillRectangle(scrim, 0, 0, ClientSize.Width, selection.Top);
                graphics.FillRectangle(scrim, 0, selection.Bottom, ClientSize.Width,
                    ClientSize.Height - selection.Bottom);
                graphics.FillRectangle(scrim, 0, selection.Top, selection.Left, selection.Height);
                graphics.FillRectangle(scrim, selection.Right, selection.Top, ClientSize.Width - selection.Right,
                    selection.Height);
            }
        }

        private void DrawCrosshairs(Graphics graphics, Rectangle monitor)
        {
            using (var guide = new Pen(Color.FromArgb(148, Color.White)) { DashStyle = DashStyle.Dot })
            {
                graphics.DrawLine(guide, monitor.Left, pointer.Y, monitor.Right - 1, pointer.Y);
                graphics.DrawLine(guide, pointer.X, monitor.Top, pointer.X, monitor.Bottom - 1);
            }
        }

        private void DrawHint(Graphics graphics, Rectangle monitor)
        {
            if (monitor.Width < 64 || monitor.Height < 80)
                return;
            const string hint = "Space  Cửa sổ   ·   Enter  Toàn desktop   ·   Esc  Hủy";
            int width = Math.Min(monitor.Width - 16, Math.Max(345, TextRenderer.MeasureText(graphics, hint, Font).Width + 32));
            var bounds = new Rectangle(monitor.Left + (monitor.Width - width) / 2, monitor.Top + 18, width, 65);
            DrawCard(graphics, bounds);
            var title = new Rectangle(bounds.Left + 14, bounds.Top + 9, bounds.Width - 28, 22);
            DrawLabel(graphics, "Kéo để chọn vùng hoặc bấm để chụp", title, DesktopStyle.Heading, theme.Text);
            title.Offset(0, 24);
            DrawLabel(graphics, hint, title, Font, theme.Muted);
        }

        private void DrawSelection(Graphics graphics, Rectangle selection, Rectangle monitor)
        {
            using (var border = new Pen(accent, 2))
                graphics.DrawRectangle(border, selection.Left, selection.Top, Math.Max(0, selection.Width - 1),
                    Math.Max(0, selection.Height - 1));

            if (hasDragged)
            {
                using (var handle = new SolidBrush(accent))
                {
                    graphics.FillRectangle(handle, selection.Left - 3, selection.Top - 3, 6, 6);
                    graphics.FillRectangle(handle, selection.Right - 3, selection.Top - 3, 6, 6);
                    graphics.FillRectangle(handle, selection.Left - 3, selection.Bottom - 3, 6, 6);
                    graphics.FillRectangle(handle, selection.Right - 3, selection.Bottom - 3, 6, 6);
                }
            }

            string dimensions = selection.Width + " × " + selection.Height;
            var size = TextRenderer.MeasureText(graphics, dimensions, Font);
            int x = Math.Max(monitor.Left + 2, Math.Min(selection.Left, monitor.Right - size.Width - 20));
            int y = selection.Top - size.Height - 14;
            if (y < monitor.Top + 2)
                y = Math.Max(monitor.Top + 2, Math.Min(selection.Bottom + 5, monitor.Bottom - size.Height - 12));
            DrawCard(graphics, new Rectangle(x, y, size.Width + 16, size.Height + 8), dimensions);
        }

        private void DrawMagnifier(Graphics graphics, Rectangle monitor)
        {
            if (monitor.Width < LensCardWidth + 12 || monitor.Height < LensSize + LensCaptionHeight + 12)
                return;

            int x = pointer.X + 24;
            int y = pointer.Y + 24;
            if (x + LensCardWidth + 5 >= monitor.Right)
                x = pointer.X - LensCardWidth - 24;
            if (y + LensSize + LensCaptionHeight + 5 >= monitor.Bottom)
                y = pointer.Y - LensSize - LensCaptionHeight - 24;
            x = Math.Max(monitor.Left + 5, x);
            y = Math.Max(monitor.Top + 5, y);

            int lensX = x + (LensCardWidth - LensSize) / 2;
            var lens = new Rectangle(lensX, y, LensSize, LensSize);
            var sample = new Rectangle(pointer.X - LensRadius, pointer.Y - LensRadius, 2 * LensRadius, 2 * LensRadius);
            var available = Rectangle.Intersect(sample, new Rectangle(Point.Empty, screenshot.Size));
            var destination = new Rectangle(lensX + (available.X - sample.X) * LensZoom,
                y + (available.Y - sample.Y) * LensZoom, available.Width * LensZoom, available.Height * LensZoom);

            DrawCard(graphics, new Rectangle(x, y - 4, LensCardWidth, LensSize + LensCaptionHeight + 8));
            graphics.FillRectangle(Brushes.Black, lens);
            var state = graphics.Save();
            graphics.InterpolationMode = InterpolationMode.NearestNeighbor;
            graphics.PixelOffsetMode = PixelOffsetMode.Half;
            graphics.DrawImage(screenshot, destination, available, GraphicsUnit.Pixel);
            graphics.Restore(state);

            int middle = LensRadius * LensZoom;
            using (var grid = new Pen(Color.FromArgb(80, Color.White)))
            using (var cross = new Pen(Color.FromArgb(188, Color.White)))
            using (var border = new Pen(accent))
            {
                for (int offset = LensZoom; offset < LensSize; offset += LensZoom)
                {
                    graphics.DrawLine(grid, lensX + offset, y, lensX + offset, y + LensSize);
                    graphics.DrawLine(grid, lensX, y + offset, lensX + LensSize, y + offset);
                }
                graphics.DrawLine(cross, lensX, y + middle, lensX + LensSize, y + middle);
                graphics.DrawLine(cross, lensX + middle, y, lensX + middle, y + LensSize);
                graphics.DrawRectangle(border, lensX + middle, y + middle, LensZoom, LensZoom);
            }

            var pixel = screenshot.GetPixel(pointer.X, pointer.Y);
            string readout = string.Format("{0}, {1}   #{2:X2}{3:X2}{4:X2}", pointer.X + desktop.X,
                pointer.Y + desktop.Y, pixel.R, pixel.G, pixel.B);
            var caption = new Rectangle(x, y + LensSize, LensCardWidth, LensCaptionHeight);
            DrawLabel(graphics, readout, new Rectangle(caption.Left + 8, caption.Top, caption.Width - 28, caption.Height),
                Font, theme.Text);
            using (var swatch = new SolidBrush(pixel))
            {
                var swatchBounds = new Rectangle(caption.Right - 16, caption.Top + 7, 10, 10);
                graphics.FillRectangle(swatch, swatchBounds);
                using (var outline = new Pen(theme.Line))
                    graphics.DrawRectangle(outline, swatchBounds);
            }
        }

        private void DrawCard(Graphics graphics, Rectangle bounds, string label)
        {
            DrawCard(graphics, bounds);
            DrawLabel(graphics, label, bounds, Font, theme.Text);
        }

        private void DrawCard(Graphics graphics, Rectangle bounds)
        {
            var state = graphics.Save();
            graphics.SmoothingMode = SmoothingMode.AntiAlias;
            using (var path = DesktopStyle.Rounded(bounds, 8))
            using (var fill = new SolidBrush(theme.Window))
            using (var outline = new Pen(theme.Line))
            {
                graphics.FillPath(fill, path);
                graphics.DrawPath(outline, path);
            }
            graphics.Restore(state);
        }

        private static void DrawLabel(Graphics graphics, string label, Rectangle bounds, Font font, Color color)
        {
            TextRenderer.DrawText(graphics, label, font, bounds, color, TextFormatFlags.HorizontalCenter |
                TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis);
        }

        private Point ClientPoint(Point world)
        {
            return new Point(world.X - desktop.X, world.Y - desktop.Y);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (focusKeys != null)
                    focusKeys.Dispose();
                if (screenshot != null)
                    screenshot.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
