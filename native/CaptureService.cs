using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
using Timer = System.Windows.Forms.Timer;

namespace ScreenShotToolNative
{
    public static class CaptureService
    {
        private static GlobalHotkey cancelHotkey;
        private static Timer pending;
        private static CaptureOverlay overlay;
        private static CaptureToast toast;

        public static void Start(int delaySeconds, AppSettings settings, Action<Bitmap> onCaptured)
        {
            if (onCaptured == null)
                throw new ArgumentNullException(nameof(onCaptured));
            if (cancelHotkey != null)
                return;

            cancelHotkey = new GlobalHotkey(CancelCapture);
            try
            {
                // A full down/up can arrive between polling ticks, especially when the desktop keeps focus.
                bool registered = cancelHotkey.Register(Hotkey.FromKey(Keys.Escape, 0));
                int delay = (int)Math.Min(int.MaxValue, Math.Max(90L, (long)delaySeconds * 1000));
                var wait = registered ? null : Stopwatch.StartNew();
                bool escapeWasDown = !registered && CaptureNative.IsKeyDown(Keys.Escape);
                pending = new Timer { Interval = registered ? delay : 20 };
                pending.Tick += delegate
                {
                    if (!registered)
                    {
                        bool escapeDown = CaptureNative.IsKeyDown(Keys.Escape);
                        if (escapeDown && !escapeWasDown)
                        {
                            CancelCapture();
                            return;
                        }
                        escapeWasDown = escapeDown;
                        if (wait.ElapsedMilliseconds < delay)
                            return;
                    }

                    StopDelay();
                    ShowOverlay(settings, onCaptured);
                };
                pending.Start();
            }
            catch
            {
                EndCapture();
                throw;
            }
        }

        private static void CancelCapture()
        {
            if (overlay != null)
                overlay.Close();
            else
                EndCapture();
        }

        private static void StopDelay()
        {
            pending?.Dispose();
            pending = null;
        }

        private static void EndCapture()
        {
            StopDelay();
            cancelHotkey?.Dispose();
            cancelHotkey = null;
            overlay = null;
        }

        private static void ShowOverlay(AppSettings settings, Action<Bitmap> onCaptured)
        {
            Bitmap screenshot = null;
            try
            {
                var desktop = SystemInformation.VirtualScreen;
                screenshot = CaptureNative.ReadDesktop(desktop);
                var windows = CaptureNative.VisibleWindows(desktop);
                var created = new CaptureOverlay(screenshot, desktop, windows, settings != null && settings.DarkTheme, onCaptured);
                screenshot = null;
                overlay = created;
                created.FormClosed += delegate { EndCapture(); };
                created.Show();
                if (!created.IsDisposed)
                    created.Activate();
            }
            catch (Exception exception)
            {
                if (overlay != null)
                    overlay.Dispose();
                EndCapture();
                if (settings != null)
                    settings.Log("Không thể chụp màn hình. " + exception.Message);
                DesktopMessage.ShowWithTheme(DesktopStyle.For(settings?.DarkTheme ?? false), "Không thể chụp màn hình", exception.Message);
            }
            finally
            {
                if (screenshot != null)
                    screenshot.Dispose();
            }
        }

        public static void Notify(Bitmap image, AppSettings settings, Action<Bitmap> onEdit, byte[] png = null)
        {
            if (image == null)
                throw new ArgumentNullException(nameof(image));

            int pngSize = 0;
            bool copied = false;
            try
            {
                png = png ?? CaptureNative.EncodePng(image);
                pngSize = png.Length;
                CaptureNative.WriteClipboard(image, png);
                copied = true;
            }
            catch (Exception exception)
            {
                if (settings != null)
                    settings.Log("Không thể sao chép ảnh chụp vào clipboard. " + exception.Message);
            }

            CaptureToast created = null;
            try
            {
                if (toast != null)
                    toast.Close();
                created = new CaptureToast(image, settings != null && settings.DarkTheme, copied, pngSize, onEdit);
                toast = created;
                toast.FormClosed += delegate { toast = null; };
                toast.Present();
            }
            catch
            {
                toast = null;
                if (created != null)
                    created.Dispose();
                else
                    image.Dispose();
                throw;
            }
        }

        public static void Copy(Bitmap image)
        {
            if (image == null)
                throw new ArgumentNullException(nameof(image));
            CaptureNative.WriteClipboard(image, CaptureNative.EncodePng(image));
        }

        public static void Pin(Bitmap image) => Pin(image, false);

        internal static void Pin(Bitmap image, bool dark)
        {
            if (image == null)
                throw new ArgumentNullException(nameof(image));

            PinnedCapture created = null;
            try
            {
                created = new PinnedCapture(image, dark);
                created.Show();
                created.Activate();
            }
            catch
            {
                if (created != null)
                    created.Dispose();
                else
                    image.Dispose();
                throw;
            }
        }
    }

    internal static class CaptureNative
    {
        private const uint SourceCopy = 0x00CC0020;
        private const uint CaptureLayeredWindows = 0x40000000;
        private const int Dib = 8;
        private const uint MoveableZeroedMemory = 0x0042;

        internal static bool IsKeyDown(Keys key)
        {
            return (GetAsyncKeyState((int)key) & 0x8000) != 0;
        }

        internal static Bitmap ReadDesktop(Rectangle desktop)
        {
            var image = new Bitmap(desktop.Width, desktop.Height, PixelFormat.Format32bppRgb);
            try
            {
                using (var output = Graphics.FromImage(image))
                {
                    var source = GetDC(IntPtr.Zero);
                    if (source == IntPtr.Zero)
                        throw new Win32Exception();
                    try
                    {
                        var target = output.GetHdc();
                        try
                        {
                            if (!BitBlt(target, 0, 0, desktop.Width, desktop.Height, source, desktop.X, desktop.Y,
                                SourceCopy | CaptureLayeredWindows))
                                throw new Win32Exception();
                        }
                        finally
                        {
                            output.ReleaseHdc(target);
                        }
                    }
                    finally
                    {
                        ReleaseDC(IntPtr.Zero, source);
                    }
                }
                return image;
            }
            catch
            {
                image.Dispose();
                throw;
            }
        }

        internal static List<Rectangle> VisibleWindows(Rectangle desktop)
        {
            var windows = new List<Rectangle>();
            var shell = GetShellWindow();
            EnumWindows(delegate(IntPtr handle, IntPtr ignored)
            {
                if (!IsWindowVisible(handle) || IsIconic(handle) || GetWindowTextLength(handle) == 0 ||
                    handle == shell)
                    return true;

                int cloaked;
                if (DwmGetWindowAttribute(handle, 14, out cloaked, sizeof(int)) == 0 && cloaked != 0)
                    return true;

                NativeRectangle native;
                if (DwmGetWindowAttribute(handle, 9, out native, Marshal.SizeOf(typeof(NativeRectangle))) != 0 &&
                    !GetWindowRect(handle, out native))
                    return true;

                var bounds = Rectangle.Intersect(desktop, Rectangle.FromLTRB(native.Left, native.Top,
                    native.Right, native.Bottom));
                if (bounds.Width > 40 && bounds.Height > 40)
                {
                    bounds.Offset(-desktop.X, -desktop.Y);
                    windows.Add(bounds);
                }
                return true;
            }, IntPtr.Zero);
            return windows;
        }

        internal static byte[] EncodePng(Bitmap image)
        {
            using (var stream = new MemoryStream())
            {
                image.Save(stream, ImageFormat.Png);
                return stream.ToArray();
            }
        }

        internal static void WriteClipboard(Bitmap image, byte[] pngData)
        {
            var pngFormat = RegisterClipboardFormat("PNG");
            if (pngFormat == 0)
                throw new Win32Exception();

            IntPtr png = IntPtr.Zero;
            IntPtr dib = IntPtr.Zero;
            var owner = new NativeWindow();
            try
            {
                png = AllocateClipboardData(pngData);
                dib = CreateDib(image);
                owner.CreateHandle(new CreateParams { Parent = new IntPtr(-3) });
                OpenClipboardWithRetry(owner.Handle);
                try
                {
                    if (!EmptyClipboard())
                        throw new Win32Exception();
                    PublishClipboardData(pngFormat, ref png);
                    PublishClipboardData(Dib, ref dib);
                }
                finally
                {
                    CloseClipboard();
                }
            }
            finally
            {
                owner.DestroyHandle();
                if (png != IntPtr.Zero)
                    GlobalFree(png);
                if (dib != IntPtr.Zero)
                    GlobalFree(dib);
            }
        }

        private static void OpenClipboardWithRetry(IntPtr owner)
        {
            const int attempts = 4;
            for (int attempt = 1; attempt <= attempts; attempt++)
            {
                if (OpenClipboard(owner))
                    return;
                if (attempt == attempts)
                    throw new Win32Exception();
                Thread.Sleep(35);
            }
        }

        private static IntPtr CreateDib(Bitmap image)
        {
            if (image.PixelFormat == PixelFormat.Format32bppArgb || image.PixelFormat == PixelFormat.Format32bppRgb)
                return CreateDibFrom32Bit(image);

            using (var converted = new Bitmap(image.Width, image.Height, PixelFormat.Format32bppArgb))
            {
                using (var graphics = Graphics.FromImage(converted))
                    graphics.DrawImageUnscaled(image, 0, 0);
                return CreateDibFrom32Bit(converted);
            }
        }

        private static IntPtr CreateDibFrom32Bit(Bitmap image)
        {
            const int headerLength = 40;
            int rowSize = checked((image.Width * 3 + 3) & ~3);
            int imageSize = checked(rowSize * image.Height);
            var handle = GlobalAlloc(MoveableZeroedMemory, (UIntPtr)checked(headerLength + imageSize));
            if (handle == IntPtr.Zero)
                throw new Win32Exception();

            try
            {
                var target = GlobalLock(handle);
                if (target == IntPtr.Zero)
                    throw new Win32Exception();
                try
                {
                    Marshal.WriteInt32(target, 0, headerLength);
                    Marshal.WriteInt32(target, 4, image.Width);
                    Marshal.WriteInt32(target, 8, image.Height);
                    Marshal.WriteInt16(target, 12, 1);
                    Marshal.WriteInt16(target, 14, 24);
                    Marshal.WriteInt32(target, 20, imageSize);
                    WriteDibRows(image, IntPtr.Add(target, headerLength), rowSize);
                }
                finally
                {
                    GlobalUnlock(handle);
                }
                return handle;
            }
            catch
            {
                GlobalFree(handle);
                throw;
            }
        }

        private static void WriteDibRows(Bitmap image, IntPtr target, int rowSize)
        {
            var bounds = new Rectangle(Point.Empty, image.Size);
            var pixels = image.LockBits(bounds, ImageLockMode.ReadOnly, image.PixelFormat);
            try
            {
                int[] sourceRow = new int[image.Width];
                byte[] targetRow = new byte[rowSize];
                bool hasAlpha = image.PixelFormat == PixelFormat.Format32bppArgb;
                for (int y = 0; y < image.Height; y++)
                {
                    Marshal.Copy(IntPtr.Add(pixels.Scan0, y * pixels.Stride), sourceRow, 0, sourceRow.Length);
                    int offset = 0;
                    foreach (int pixel in sourceRow)
                    {
                        int alpha = hasAlpha ? (int)((uint)pixel >> 24) : 255;
                        int blue = pixel & 255;
                        int green = (pixel >> 8) & 255;
                        int red = (pixel >> 16) & 255;
                        if (alpha != 255)
                        {
                            int white = 255 * (255 - alpha) + 127;
                            blue = (blue * alpha + white) / 255;
                            green = (green * alpha + white) / 255;
                            red = (red * alpha + white) / 255;
                        }
                        targetRow[offset++] = (byte)blue;
                        targetRow[offset++] = (byte)green;
                        targetRow[offset++] = (byte)red;
                    }
                    Marshal.Copy(targetRow, 0, IntPtr.Add(target, (image.Height - 1 - y) * rowSize), rowSize);
                }
            }
            finally
            {
                image.UnlockBits(pixels);
            }
        }

        private static IntPtr AllocateClipboardData(byte[] bytes)
        {
            var handle = GlobalAlloc(MoveableZeroedMemory, (UIntPtr)bytes.Length);
            if (handle == IntPtr.Zero)
                throw new Win32Exception();

            try
            {
                var address = GlobalLock(handle);
                if (address == IntPtr.Zero)
                    throw new Win32Exception();
                try
                {
                    Marshal.Copy(bytes, 0, address, bytes.Length);
                }
                finally
                {
                    GlobalUnlock(handle);
                }
                return handle;
            }
            catch
            {
                GlobalFree(handle);
                throw;
            }
        }

        private static void PublishClipboardData(uint format, ref IntPtr handle)
        {
            if (SetClipboardData(format, handle) == IntPtr.Zero)
                throw new Win32Exception();
            handle = IntPtr.Zero;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct NativeRectangle
        {
            public int Left;
            public int Top;
            public int Right;
            public int Bottom;
        }

        private delegate bool WindowCallback(IntPtr window, IntPtr context);

        [DllImport("user32.dll")]
        private static extern short GetAsyncKeyState(int key);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern IntPtr GetDC(IntPtr window);
        [DllImport("user32.dll")]
        private static extern int ReleaseDC(IntPtr window, IntPtr dc);
        [DllImport("gdi32.dll", SetLastError = true)]
        private static extern bool BitBlt(IntPtr destination, int x, int y, int width, int height, IntPtr source,
            int sourceX, int sourceY, uint operation);
        [DllImport("user32.dll")]
        private static extern bool EnumWindows(WindowCallback callback, IntPtr context);
        [DllImport("user32.dll")]
        private static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll")]
        private static extern bool IsIconic(IntPtr window);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetWindowTextLength(IntPtr window);
        [DllImport("user32.dll")]
        private static extern IntPtr GetShellWindow();
        [DllImport("user32.dll")]
        private static extern bool GetWindowRect(IntPtr window, out NativeRectangle rectangle);
        [DllImport("dwmapi.dll")]
        private static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out NativeRectangle rectangle, int size);
        [DllImport("dwmapi.dll")]
        private static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out int value, int size);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern uint RegisterClipboardFormat(string format);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool OpenClipboard(IntPtr owner);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool CloseClipboard();
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool EmptyClipboard();
        [DllImport("user32.dll", SetLastError = true)]
        private static extern IntPtr SetClipboardData(uint format, IntPtr data);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr GlobalAlloc(uint flags, UIntPtr size);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr GlobalLock(IntPtr memory);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool GlobalUnlock(IntPtr memory);
        [DllImport("kernel32.dll")]
        private static extern IntPtr GlobalFree(IntPtr memory);
    }
}
