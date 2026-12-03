using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal static class CaptureSmoke
    {
        [STAThread]
        internal static int Main()
        {
            CheckVisualSnapping();
            CheckSelections();
            CheckCaptureCancellation();
            CheckMixedDpiLayouts();
            CheckClipboardPayloads();
            CheckToastActivation();
            Console.WriteLine("Capture smoke passed: visual snapping, region selection, cancellation, PNG, DIB and toast.");
            return 0;
        }

        private static void CheckToastActivation()
        {
            var clickTargets = new[] { new Point(30, 24), new Point(45, 68), new Point(155, 51),
                new Point(180, 76), new Point(354, 22), new Point(250, 119), new Point(370, 100) };
            foreach (Point location in clickTargets)
            {
                var image = new Bitmap(96, 54);
                image.SetPixel(12, 10, Color.DarkOrange);
                Bitmap opened = null;
                using (var toast = new CaptureToast(image, false, true, 0, result => opened = result))
                {
                    toast.Present();
                    var point = new Point(location.X * toast.ClientSize.Width / 384,
                        location.Y * toast.ClientSize.Height / 128);
                    var target = toast.GetChildAtPoint(point) as Button;
                    Require(target != null && target == toast.AcceptButton, "A toast area has no editor action.");
                    SendMouse(target.Handle, 0x0201, point, true);
                    SendMouse(target.Handle, 0x0202, point, false);
                    using (opened)
                    {
                        Require(toast.IsDisposed && opened != null && opened != image &&
                            opened.GetPixel(12, 10) == Color.FromArgb(Color.DarkOrange.ToArgb()),
                            "The toast action did not open an independent copy of the capture and close.");
                    }
                }
            }

            var capture = new Bitmap(96, 54);
            using (var graphics = Graphics.FromImage(capture))
                graphics.Clear(Color.DarkOrange);
            bool editorOpened = false;
            using (var toast = new CaptureToast(capture, true, true, 0, result =>
            {
                result.Dispose();
                editorOpened = true;
            }))
            {
                toast.Present();
                var point = new Point(333 * toast.ClientSize.Width / 384, 79 * toast.ClientSize.Height / 128);
                var pin = toast.GetChildAtPoint(point) as Button;
                Require(pin != null && pin.Text == "Ghim", "The pin button was not reachable on the toast.");
                Point pinPoint = pin.PointToClient(toast.PointToScreen(point));
                SendMouse(pin.Handle, 0x0201, pinPoint, true);
                SendMouse(pin.Handle, 0x0202, pinPoint, false);
                using (var pinned = FindPinnedCapture())
                {
                    Require(toast.IsDisposed && !editorOpened && pinned != null && pinned.TopMost,
                        "Clicking Ghim did not close the toast and show the pinned capture.");
                    var source = (Bitmap)typeof(PinnedCapture).GetField("image",
                        BindingFlags.Instance | BindingFlags.NonPublic).GetValue(pinned);
                    Require(source != capture && source.Size == new Size(96, 54) &&
                        source.GetPixel(12, 10).ToArgb() == Color.DarkOrange.ToArgb(),
                        "The pinned window did not receive an independent copy of the source capture.");
                    using (var rendered = new Bitmap(pinned.Width, pinned.Height))
                    {
                        pinned.DrawToBitmap(rendered, pinned.ClientRectangle);
                        Require(rendered.GetPixel(rendered.Width / 2, rendered.Height / 2).ToArgb() == Color.DarkOrange.ToArgb(),
                            "The pinned window did not render the source capture.");
                    }
                }
            }
        }

        private static Form FindPinnedCapture()
        {
            foreach (Form form in Application.OpenForms)
                if (form is PinnedCapture)
                    return form;
            return null;
        }

        private static void CheckVisualSnapping()
        {
            var panel = new Rectangle(30, 24, 300, 190);
            var button = new Rectangle(88, 70, 136, 64);
            using (var image = new Bitmap(400, 300, PixelFormat.Format32bppRgb))
            {
                using (var graphics = Graphics.FromImage(image))
                {
                    graphics.Clear(Color.DarkSlateGray);
                    graphics.FillRectangle(Brushes.AliceBlue, panel);
                    graphics.FillRectangle(Brushes.SteelBlue, button);
                    // Text and a horizontal separator should not displace the rectangular targets.
                    graphics.DrawString("ScreenShotTool", SystemFonts.DefaultFont, Brushes.White, 96, 82);
                    graphics.DrawLine(Pens.Black, 60, 150, 280, 150);
                }
                var candidates = CaptureSmartTargets.Sample(image).Find();
                Require(candidates.Exists(candidate => EdgesMatch(candidate, panel)), "The outer panel was missed.");
                Require(candidates.Exists(candidate => EdgesMatch(candidate, button)), "The inner button was missed.");
            }
        }

        private static bool EdgesMatch(Rectangle actual, Rectangle expected)
        {
            const int tolerance = 3;
            return Math.Abs(actual.Left - expected.Left) <= tolerance && Math.Abs(actual.Top - expected.Top) <= tolerance &&
                Math.Abs(actual.Right - expected.Right) <= tolerance && Math.Abs(actual.Bottom - expected.Bottom) <= tolerance;
        }

        private static void CheckSelections()
        {
            var target = new Rectangle(30, 24, 80, 60);
            var windows = new List<Rectangle> { target, new Rectangle(0, 0, 155, 120) };
            CheckSelection(windows, overlay => MouseGesture(overlay, 35, 30), target.Size, new Point(5, 6));
            CheckSelection(windows, overlay => MouseGesture(overlay, 180, 155), new Size(125, 110), Point.Empty);
            CheckSelection(windows, overlay => Press(overlay, Keys.Enter), new Size(160, 140), new Point(35, 30));
            CheckSelection(new List<Rectangle>(), overlay => Press(overlay, Keys.Space), new Size(160, 140), new Point(35, 30));

            bool published = false;
            var cancelled = new Bitmap(160, 140, PixelFormat.Format32bppRgb);
            using (var overlay = new CaptureOverlay(cancelled, new Rectangle(-200, -80, 160, 140), windows, false,
                bitmap => { bitmap.Dispose(); published = true; }))
            {
                Press(overlay, Keys.Escape);
                Require(!published, "Escape published a capture.");
            }
        }

        private static void CheckCaptureCancellation()
        {
            const BindingFlags state = BindingFlags.NonPublic | BindingFlags.Static;
            var hotkeyField = typeof(CaptureService).GetField("cancelHotkey", state);
            var timerField = typeof(CaptureService).GetField("pending", state);
            var overlayField = typeof(CaptureService).GetField("overlay", state);
            bool published = false;
            Action<Bitmap> publish = bitmap => { bitmap.Dispose(); published = true; };

            CaptureService.Start(1, null, publish);
            var hotkey = (GlobalHotkey)hotkeyField.GetValue(null);
            Require(hotkey != null && hotkey.Handle != IntPtr.Zero && timerField.GetValue(null) != null,
                "Escape was not armed before the capture delay.");
            SendEscapeHotkey(hotkey.Handle);
            Require(hotkey.Handle == IntPtr.Zero && timerField.GetValue(null) == null && overlayField.GetValue(null) == null,
                "Escape did not release the capture delay and its hotkey window.");
            PumpUntil(() => false, 1100);
            Require(!published && overlayField.GetValue(null) == null, "A canceled delay still opened the capture overlay.");

            CaptureService.Start(0, null, publish);
            PumpUntil(() => overlayField.GetValue(null) != null, 4000);
            var overlay = (CaptureOverlay)overlayField.GetValue(null);
            Require(overlay != null && overlay.Visible, "Capture did not reopen after Escape canceled a delay.");
            hotkey = (GlobalHotkey)hotkeyField.GetValue(null);
            SendMouse(overlay.Handle, 0x0201, new Point(14, 14), true);
            SendMouse(overlay.Handle, 0x0200, new Point(64, 53), true);
            SendEscapeHotkey(hotkey.Handle);
            Require(overlay.IsDisposed && hotkey.Handle == IntPtr.Zero && overlayField.GetValue(null) == null && !published,
                "Escape did not dispose the selection and clear capture state without publishing an image.");

            // A foreground overlay must respond to the normal WinForms key path as well.
            CaptureService.Start(0, null, publish);
            PumpUntil(() => overlayField.GetValue(null) != null, 4000);
            overlay = (CaptureOverlay)overlayField.GetValue(null);
            Require(overlay != null && overlay.Visible, "Capture did not reopen after Escape canceled selection.");
            var key = Message.Create(overlay.Handle, 0x0100, new IntPtr((int)Keys.Escape), new IntPtr(1));
            Require(overlay.PreProcessMessage(ref key) && overlay.IsDisposed && !published,
                "The overlay's focused Escape key did not cancel the capture.");
        }

        private static void SendEscapeHotkey(IntPtr hotkeyWindow)
        {
            const uint hotkeyMessage = 0x0312;
            SendMessage(hotkeyWindow, hotkeyMessage, new IntPtr(1), new IntPtr((int)Keys.Escape << 16));
        }

        private static void PumpUntil(Func<bool> done, int milliseconds)
        {
            var timeout = Stopwatch.StartNew();
            while (!done() && timeout.ElapsedMilliseconds < milliseconds)
            {
                Application.DoEvents();
                Thread.Sleep(5);
            }
        }

        private static void CheckSelection(List<Rectangle> windows, Action<CaptureOverlay> select,
            Size expectedSize, Point expectedPixel)
        {
            bool published = false;
            var image = new Bitmap(160, 140, PixelFormat.Format32bppRgb);
            image.SetPixel(35, 30, Color.Aquamarine);
            // A negative virtual origin does not change the frozen bitmap's local pixel coordinates.
            using (var overlay = new CaptureOverlay(image, new Rectangle(-200, -80, 160, 140), windows, false, bitmap =>
            {
                using (bitmap)
                {
                    Require(bitmap.Size == expectedSize, "Selection was clipped to an incorrect size.");
                    Require(bitmap.GetPixel(expectedPixel.X, expectedPixel.Y).ToArgb() == Color.Aquamarine.ToArgb(),
                        "Selection returned the wrong frozen pixels.");
                }
                published = true;
            }))
            {
                select(overlay);
                Require(published, "Selection did not publish a capture.");
            }
        }

        private static void MouseGesture(CaptureOverlay overlay, int endX, int endY)
        {
            const BindingFlags instance = BindingFlags.NonPublic | BindingFlags.Instance;
            var type = typeof(CaptureOverlay);
            type.GetMethod("OnMouseDown", instance).Invoke(overlay,
                new object[] { new MouseEventArgs(MouseButtons.Left, 1, 35, 30, 0) });
            type.GetMethod("OnMouseUp", instance).Invoke(overlay,
                new object[] { new MouseEventArgs(MouseButtons.Left, 1, endX, endY, 0) });
        }

        private static void Press(CaptureOverlay overlay, Keys key)
        {
            var handler = typeof(CaptureOverlay).GetMethod("HandleKey", BindingFlags.NonPublic | BindingFlags.Instance);
            Require((bool)handler.Invoke(overlay, new object[] { key }), "The overlay did not handle " + key + ".");
        }

        private static void CheckMixedDpiLayouts()
        {
            // These are modeled physical bounds. The DPI values turn virtual fixture points
            // into screen pixels once, as Windows does before delivering pointer messages.
            CheckMixedDpiLayout(new Rectangle(-2560, -480, 2560, 1440), 144, new Point(1679, 331),
                new Rectangle(0, 0, 1920, 1080), 96, new Point(38, 85), "150% left of 100%");
            CheckMixedDpiLayout(new Rectangle(-210, -420, 560, 420), 168, new Point(158, 210),
                new Rectangle(0, 0, 600, 450), 120, new Point(169, 30), "175% above 125%");
        }

        private static void CheckMixedDpiLayout(Rectangle first, int firstDpi, Point firstLogical,
            Rectangle second, int secondDpi, Point secondLogical, string description)
        {
            Rectangle desktop = Rectangle.Union(first, second);
            Point firstPixel = ToPhysical(first, firstDpi, firstLogical);
            Point secondPixel = ToPhysical(second, secondDpi, secondLogical);
            Point firstLocal = ToLocal(desktop, firstPixel);
            Point secondLocal = ToLocal(desktop, secondPixel);
            Rectangle drag = Rectangle.FromLTRB(firstLocal.X, firstLocal.Y, secondLocal.X, secondLocal.Y);
            Require(first.Contains(firstPixel) && second.Contains(secondPixel) &&
                drag.Width > 10 && drag.Height > 10, "The modeled drag must cross the display seam.");

            var windows = new List<Rectangle>
            {
                new Rectangle(secondLocal.X - 13, secondLocal.Y - 15, 59, 48),
                new Rectangle(secondLocal.X - 25, secondLocal.Y - 24, 102, 76)
            };
            var monitors = new[] { first, second };
            AssertMixedSelection(desktop, monitors, windows, secondPixel, drag, overlay =>
            {
                IntPtr handle = overlay.Handle;
                Require(GetWindowRect(handle, out NativeRect actual) && actual.Rectangle == desktop,
                    "The real overlay HWND was not positioned in physical virtual-screen pixels.");
                var origin = new NativePoint();
                Require(ClientToScreen(handle, ref origin) && origin.X == desktop.X && origin.Y == desktop.Y,
                    "The overlay HWND client origin did not match the frozen desktop origin.");

                var suggested = new NativeRect
                {
                    Left = desktop.X + 19, Top = desktop.Y + 13,
                    Right = desktop.Right + 135, Bottom = desktop.Bottom + 95
                };
                SendDpiChanged(handle, secondDpi, suggested);
                Require(GetWindowRect(handle, out actual) && actual.Rectangle == desktop,
                    "A DPI-change message resized the physical-pixel overlay.");

                SendMouse(handle, 0x0200, firstLocal, false);
                Require(CurrentMonitor(overlay) == ToLocal(desktop, first),
                    "Overlay guides used the wrong monitor before crossing the seam.");
                SendMouse(handle, 0x0201, firstLocal, true);
                SendMouse(handle, 0x0200, secondLocal, true);
                Require(CurrentMonitor(overlay) == ToLocal(desktop, second),
                    "Overlay guides used the wrong monitor after crossing the seam.");
                SendMouse(handle, 0x0202, secondLocal, false);
            });
            AssertMixedSelection(desktop, monitors, windows, firstPixel,
                new Rectangle(Point.Empty, desktop.Size), overlay => Press(overlay, Keys.Enter));
            AssertMixedSelection(desktop, monitors, windows, secondPixel, windows[0],
                overlay => Press(overlay, Keys.Space));
            AssertMixedSelection(desktop, monitors, windows, firstPixel,
                new Rectangle(Point.Empty, desktop.Size), overlay => Press(overlay, Keys.Space));
            AssertMixedSelection(desktop, monitors, windows, secondPixel, Rectangle.Empty, overlay =>
            {
                SendMouse(overlay.Handle, 0x0201, firstLocal, true);
                SendMouse(overlay.Handle, 0x0200, secondLocal, true);
                Press(overlay, Keys.Escape);
            });

            Console.WriteLine("Simulated DPI layout {0}: physical HWND, cross-seam {1}×{2}, Enter, Space, Escape.",
                description, drag.Width, drag.Height);
        }

        private static Point ToPhysical(Rectangle monitor, int dpi, Point logical)
        {
            return new Point(monitor.X + (int)Math.Round(logical.X * dpi / 96.0),
                monitor.Y + (int)Math.Round(logical.Y * dpi / 96.0));
        }

        private static Point ToLocal(Rectangle desktop, Point point)
        {
            return new Point(point.X - desktop.X, point.Y - desktop.Y);
        }

        private static Rectangle ToLocal(Rectangle desktop, Rectangle bounds)
        {
            return new Rectangle(ToLocal(desktop, bounds.Location), bounds.Size);
        }

        private static Rectangle CurrentMonitor(CaptureOverlay overlay)
        {
            var handler = typeof(CaptureOverlay).GetMethod("PointerMonitor", BindingFlags.NonPublic | BindingFlags.Instance);
            return (Rectangle)handler.Invoke(overlay, null);
        }

        private static void AssertMixedSelection(Rectangle desktop, Rectangle[] monitors,
            List<Rectangle> windows, Point cursor, Rectangle expected, Action<CaptureOverlay> select)
        {
            bool published = false;
            Bitmap image = CreatePixelFixture(desktop);
            using (var overlay = new CaptureOverlay(image, desktop, windows, false, bitmap =>
            {
                using (bitmap)
                {
                    Require(!expected.IsEmpty, "Escape published a mixed-DPI capture.");
                    Require(bitmap.Size == expected.Size, "A mixed-DPI crop returned different physical dimensions.");
                    AssertPixels(bitmap, desktop.X + expected.X, desktop.Y + expected.Y);
                }
                published = true;
            }, monitors, () => cursor))
            {
                select(overlay);
                Require(published == !expected.IsEmpty, "The mixed-DPI command did not publish as expected.");
            }
        }

        private static Bitmap CreatePixelFixture(Rectangle desktop)
        {
            var image = new Bitmap(desktop.Width, desktop.Height, PixelFormat.Format32bppRgb);
            BitmapData data = image.LockBits(new Rectangle(Point.Empty, desktop.Size), ImageLockMode.WriteOnly,
                PixelFormat.Format32bppRgb);
            try
            {
                var row = new int[desktop.Width];
                for (int y = 0; y < desktop.Height; y++)
                {
                    for (int x = 0; x < desktop.Width; x++)
                        row[x] = PhysicalPixel(desktop.X + x, desktop.Y + y);
                    Marshal.Copy(row, 0, IntPtr.Add(data.Scan0, y * data.Stride), row.Length);
                }
            }
            finally
            {
                image.UnlockBits(data);
            }
            return image;
        }

        private static void AssertPixels(Bitmap bitmap, int left, int top)
        {
            BitmapData data = bitmap.LockBits(new Rectangle(Point.Empty, bitmap.Size), ImageLockMode.ReadOnly,
                PixelFormat.Format32bppRgb);
            try
            {
                var row = new int[bitmap.Width];
                for (int y = 0; y < bitmap.Height; y++)
                {
                    Marshal.Copy(IntPtr.Add(data.Scan0, y * data.Stride), row, 0, row.Length);
                    for (int x = 0; x < row.Length; x++)
                        if ((row[x] & 0xFFFFFF) != PhysicalPixel(left + x, top + y))
                            throw new InvalidOperationException("A mixed-DPI crop returned the wrong physical pixel at " + x + ", " + y + ".");
                }
            }
            finally
            {
                bitmap.UnlockBits(data);
            }
        }

        private static int PhysicalPixel(int x, int y)
        {
            return ((x * 73 + y * 13) & 255) << 16 | ((x * 31 + y * 57) & 255) << 8 | ((x + y * 17) & 255);
        }

        private static void SendMouse(IntPtr window, uint message, Point point, bool down)
        {
            IntPtr location = new IntPtr((ushort)point.X | (point.Y << 16));
            SendMessage(window, message, down ? new IntPtr(1) : IntPtr.Zero, location);
        }

        private static void SendDpiChanged(IntPtr window, int dpi, NativeRect suggested)
        {
            IntPtr bounds = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(NativeRect)));
            try
            {
                Marshal.StructureToPtr(suggested, bounds, false);
                SendMessage(window, 0x02E0, new IntPtr(dpi | (dpi << 16)), bounds);
            }
            finally
            {
                Marshal.FreeHGlobal(bounds);
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct NativePoint
        {
            internal int X, Y;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct NativeRect
        {
            internal int Left, Top, Right, Bottom;
            internal Rectangle Rectangle { get { return Rectangle.FromLTRB(Left, Top, Right, Bottom); } }
        }

        [DllImport("user32.dll")]
        private static extern bool GetWindowRect(IntPtr window, out NativeRect bounds);

        [DllImport("user32.dll")]
        private static extern bool ClientToScreen(IntPtr window, ref NativePoint point);

        [DllImport("user32.dll")]
        private static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);

        private static void CheckClipboardPayloads()
        {
            using (var image = new Bitmap(3, 2, PixelFormat.Format32bppArgb))
            {
                var translucent = Color.FromArgb(128, 12, 68, 172);
                image.SetPixel(0, 0, Color.Red);
                image.SetPixel(2, 1, translucent);
                using (var stream = new MemoryStream(CaptureNative.EncodePng(image)))
                using (var png = new Bitmap(stream))
                    Require(png.GetPixel(2, 1).ToArgb() == translucent.ToArgb(), "The PNG lost transparency.");

                // Inspect the clipboard-ready memory block without accessing the interactive clipboard.
                var createDib = typeof(CaptureNative).GetMethod("CreateDib", BindingFlags.NonPublic | BindingFlags.Static);
                var handle = (IntPtr)createDib.Invoke(null, new object[] { image });
                IntPtr data = GlobalLock(handle);
                try
                {
                    Require(data != IntPtr.Zero, "Could not inspect the DIB memory block.");
                    Require(Marshal.ReadInt32(data, 0) == 40 && Marshal.ReadInt32(data, 4) == 3 &&
                        Marshal.ReadInt32(data, 8) == 2 && Marshal.ReadInt16(data, 14) == 24 &&
                        Marshal.ReadInt32(data, 20) == 24, "The DIB header is invalid.");
                    Require(Marshal.ReadByte(data, 40) == 255 && Marshal.ReadByte(data, 41) == 255 &&
                        Marshal.ReadByte(data, 42) == 255, "A fully transparent pixel did not become white in the DIB.");
                    Require(Marshal.ReadByte(data, 46) == 213 && Marshal.ReadByte(data, 47) == 161 &&
                        Marshal.ReadByte(data, 48) == 133, "A translucent pixel was not blended onto white in the DIB.");
                    Require(Marshal.ReadByte(data, 52) == 0 && Marshal.ReadByte(data, 53) == 0 &&
                        Marshal.ReadByte(data, 54) == 255 && Marshal.ReadByte(data, 49) == 0,
                        "The DIB does not store bottom-up, padded BGR rows.");
                }
                finally
                {
                    if (data != IntPtr.Zero)
                        GlobalUnlock(handle);
                    GlobalFree(handle);
                }
            }
        }

        private static void Require(bool condition, string message)
        {
            if (!condition)
                throw new InvalidOperationException(message);
        }

        [DllImport("kernel32.dll")]
        private static extern IntPtr GlobalLock(IntPtr handle);

        [DllImport("kernel32.dll")]
        private static extern bool GlobalUnlock(IntPtr handle);

        [DllImport("kernel32.dll")]
        private static extern IntPtr GlobalFree(IntPtr handle);
    }
}
