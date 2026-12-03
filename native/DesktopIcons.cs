using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;

namespace ScreenShotToolNative
{
    internal enum DesktopIcon
    {
        None, Select, Crop, Erase, Pen, Highlighter, Rectangle, Ellipse, Arrow, Text, Blur,
        Folder, Save, Copy, Pin, Sun, Moon, Panel, Info, Keyboard, Close, Undo, Redo, Shuffle,
        ZoomOut, ZoomIn, Fit, FlipHorizontal, FlipVertical, RotateLeft, RotateRight,
        Capture, Timer, Power, History, Refresh, Exit, Check, Dash, Add, Chevron, Code, Document
    }

    internal static class DesktopIcons
    {
        private static readonly Lazy<Icon> App = new Lazy<Icon>(() =>
            Icon.ExtractAssociatedIcon(typeof(DesktopIcons).Assembly.Location) ?? (Icon)SystemIcons.Application.Clone());
        private static readonly Lazy<Icon> SmallApp = new Lazy<Icon>(LoadSmallAppIcon);
        internal static Icon AppIcon => App.Value;
        internal static Icon SmallAppIcon => SmallApp.Value;

        internal static void Draw(Graphics g, DesktopIcon icon, Rectangle bounds, Color color, int size)
        {
            float edge = Math.Min(size, Math.Min(bounds.Width, bounds.Height));
            if (icon == DesktopIcon.None || edge <= 0)
                return;

            var state = g.Save();
            g.TranslateTransform(bounds.X + (bounds.Width - edge) / 2, bounds.Y + (bounds.Height - edge) / 2);
            g.ScaleTransform(edge / 24, edge / 24);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (var pen = new Pen(color, 2) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
            using (var ink = new SolidBrush(color))
                DrawShape(g, pen, ink, icon);
            g.Restore(state);
        }

        private static void DrawShape(Graphics g, Pen pen, Brush ink, DesktopIcon icon)
        {
            switch (icon)
            {
                case DesktopIcon.Select:
                    Line(g, pen, 5, 3, 19, 13, 13, 14, 10, 20, 5, 3);
                    break;
                case DesktopIcon.Crop:
                    Line(g, pen, 7, 3, 7, 17, 21, 17);
                    Line(g, pen, 3, 7, 17, 7, 17, 21);
                    break;
                case DesktopIcon.Erase:
                    Line(g, pen, 3, 14, 12, 5, 15, 5, 21, 11, 13, 19, 8, 19, 3, 14);
                    Line(g, pen, 8, 9, 17, 15);
                    Line(g, pen, 13, 19, 21, 19);
                    break;
                case DesktopIcon.Pen:
                    Line(g, pen, 4, 20, 6, 13, 16, 3, 21, 8, 11, 18, 4, 20);
                    Line(g, pen, 13, 6, 18, 11);
                    break;
                case DesktopIcon.Highlighter:
                    Line(g, pen, 7, 15, 9, 10, 17, 2, 22, 7, 14, 15, 9, 17, 7, 15);
                    Line(g, pen, 7, 15, 3, 19, 8, 19, 10, 17);
                    Line(g, pen, 3, 22, 13, 22);
                    break;
                case DesktopIcon.Rectangle:
                    Box(g, pen, 3, 5, 18, 14, 2);
                    break;
                case DesktopIcon.Ellipse:
                    g.DrawEllipse(pen, 3, 5, 18, 14);
                    break;
                case DesktopIcon.Arrow:
                    Line(g, pen, 4, 20, 20, 4, 13, 4);
                    Line(g, pen, 20, 4, 20, 11);
                    break;
                case DesktopIcon.Text:
                    Line(g, pen, 4, 7, 4, 4, 20, 4, 20, 7);
                    Line(g, pen, 12, 4, 12, 20);
                    Line(g, pen, 8, 20, 16, 20);
                    break;
                case DesktopIcon.Blur:
                    g.DrawBezier(pen, 12, 3, 16, 8, 19, 10, 19, 14);
                    g.DrawBezier(pen, 19, 14, 19, 23, 5, 23, 5, 14);
                    g.DrawBezier(pen, 5, 14, 5, 10, 8, 8, 12, 3);
                    Dot(g, ink, 10, 14);
                    Dot(g, ink, 14, 16);
                    Dot(g, ink, 10, 18);
                    break;
                case DesktopIcon.Folder:
                    Line(g, pen, 3, 18, 3, 5, 9, 5, 12, 8, 20, 8, 20, 11);
                    Line(g, pen, 3, 18, 6, 11, 22, 11, 19, 19, 4, 19, 3, 18);
                    break;
                case DesktopIcon.Save:
                    Line(g, pen, 4, 3, 17, 3, 21, 7, 21, 21, 3, 21, 3, 4, 4, 3);
                    Line(g, pen, 7, 3, 7, 9, 16, 9, 16, 3);
                    Line(g, pen, 7, 21, 7, 14, 17, 14, 17, 21);
                    break;
                case DesktopIcon.Copy:
                    Box(g, pen, 8, 7, 12, 14, 2);
                    Line(g, pen, 5, 17, 4, 16, 4, 3, 16, 3);
                    break;
                case DesktopIcon.Pin:
                    Line(g, pen, 10, 3, 14, 3, 14, 8, 18, 12, 18, 14, 6, 14, 6, 12, 10, 8, 10, 3);
                    Line(g, pen, 12, 14, 12, 21);
                    break;
                case DesktopIcon.Sun:
                    g.DrawEllipse(pen, 8, 8, 8, 8);
                    Line(g, pen, 12, 3, 12, 5); Line(g, pen, 12, 19, 12, 21);
                    Line(g, pen, 3, 12, 5, 12); Line(g, pen, 19, 12, 21, 12);
                    Line(g, pen, 6, 6, 7, 7); Line(g, pen, 17, 17, 18, 18);
                    Line(g, pen, 6, 18, 7, 17); Line(g, pen, 17, 7, 18, 6);
                    break;
                case DesktopIcon.Moon:
                    using (var moon = new GraphicsPath())
                    {
                        moon.AddBezier(14, 3, 3, 4, 1, 15, 8, 20);
                        moon.AddBezier(8, 20, 13, 23, 19, 20, 21, 14);
                        moon.AddBezier(21, 14, 13, 17, 9, 10, 14, 3);
                        moon.CloseFigure();
                        g.DrawPath(pen, moon);
                    }
                    break;
                case DesktopIcon.Panel:
                    Box(g, pen, 3, 5, 18, 14, 2);
                    Line(g, pen, 14, 5, 14, 19);
                    Line(g, pen, 17, 9, 18, 9);
                    Line(g, pen, 17, 13, 18, 13);
                    break;
                case DesktopIcon.Info:
                    g.DrawEllipse(pen, 3, 3, 18, 18);
                    Dot(g, ink, 12, 8);
                    Line(g, pen, 12, 12, 12, 16);
                    break;
                case DesktopIcon.Keyboard:
                    Box(g, pen, 2, 5, 20, 14, 3);
                    for (int x = 6; x <= 18; x += 4)
                        Dot(g, ink, x, 9);
                    Line(g, pen, 8, 14, 16, 14);
                    break;
                case DesktopIcon.Close:
                    Line(g, pen, 5, 5, 19, 19); Line(g, pen, 19, 5, 5, 19);
                    break;
                case DesktopIcon.Undo:
                case DesktopIcon.Redo:
                    if (icon == DesktopIcon.Redo)
                        Mirror(g);
                    Line(g, pen, 8, 4, 3, 9, 8, 14);
                    g.DrawBezier(pen, 3, 9, 12, 9, 21, 7, 20, 15);
                    g.DrawBezier(pen, 20, 15, 20, 19, 16, 20, 12, 20);
                    break;
                case DesktopIcon.Shuffle:
                    Line(g, pen, 3, 6, 7, 6, 17, 18, 21, 18);
                    Line(g, pen, 18, 15, 21, 18, 18, 21);
                    Line(g, pen, 3, 18, 7, 18, 10, 14);
                    Line(g, pen, 14, 10, 17, 6, 21, 6);
                    Line(g, pen, 18, 3, 21, 6, 18, 9);
                    break;
                case DesktopIcon.ZoomIn:
                case DesktopIcon.ZoomOut:
                    g.DrawEllipse(pen, 3, 3, 13, 13);
                    Line(g, pen, 14, 14, 21, 21);
                    Line(g, pen, 7, 9, 12, 9);
                    if (icon == DesktopIcon.ZoomIn)
                        Line(g, pen, 9.5f, 6.5f, 9.5f, 11.5f);
                    break;
                case DesktopIcon.Fit:
                    Corners(g, pen);
                    Box(g, pen, 8, 8, 8, 8, 1);
                    break;
                case DesktopIcon.FlipHorizontal:
                case DesktopIcon.FlipVertical:
                    if (icon == DesktopIcon.FlipVertical)
                    {
                        g.TranslateTransform(24, 0);
                        g.RotateTransform(90);
                    }
                    Line(g, pen, 12, 3, 12, 21);
                    Line(g, pen, 8, 6, 3, 17, 8, 17, 8, 6);
                    Line(g, pen, 16, 6, 21, 17, 16, 17, 16, 6);
                    break;
                case DesktopIcon.RotateLeft:
                case DesktopIcon.RotateRight:
                    if (icon == DesktopIcon.RotateRight)
                        Mirror(g);
                    g.DrawArc(pen, 5, 4, 16, 16, 224, 270);
                    Line(g, pen, 4, 4, 4, 10, 10, 10);
                    break;
                case DesktopIcon.Capture:
                    Corners(g, pen);
                    g.DrawEllipse(pen, 9, 9, 6, 6);
                    break;
                case DesktopIcon.Timer:
                    g.DrawEllipse(pen, 4, 6, 16, 16);
                    Line(g, pen, 9, 2, 15, 2); Line(g, pen, 12, 2, 12, 6);
                    Line(g, pen, 12, 10, 12, 14, 15, 14);
                    break;
                case DesktopIcon.Power:
                    g.DrawArc(pen, 4, 5, 16, 16, -50, 280);
                    Line(g, pen, 12, 3, 12, 12);
                    break;
                case DesktopIcon.History:
                    g.DrawArc(pen, 4, 4, 17, 17, 205, 300);
                    Line(g, pen, 3, 5, 3, 10, 8, 10);
                    Line(g, pen, 12, 8, 12, 13, 16, 15);
                    break;
                case DesktopIcon.Refresh:
                    g.DrawArc(pen, 4, 4, 16, 16, 199, 145);
                    g.DrawArc(pen, 4, 4, 16, 16, 19, 145);
                    Line(g, pen, 20, 3, 20, 10, 14, 10);
                    Line(g, pen, 4, 21, 4, 14, 10, 14);
                    break;
                case DesktopIcon.Exit:
                    Line(g, pen, 10, 4, 4, 4, 4, 20, 10, 20);
                    Line(g, pen, 9, 12, 21, 12);
                    Line(g, pen, 17, 8, 21, 12, 17, 16);
                    break;
                case DesktopIcon.Check:
                    Line(g, pen, 4, 12, 9, 17, 20, 6);
                    break;
                case DesktopIcon.Dash:
                case DesktopIcon.Add:
                    Line(g, pen, 5, 12, 19, 12);
                    if (icon == DesktopIcon.Add)
                        Line(g, pen, 12, 5, 12, 19);
                    break;
                case DesktopIcon.Chevron:
                    Line(g, pen, 9, 5, 16, 12, 9, 19);
                    break;
                case DesktopIcon.Code:
                    Line(g, pen, 8, 7, 3, 12, 8, 17);
                    Line(g, pen, 16, 7, 21, 12, 16, 17);
                    Line(g, pen, 14, 5, 10, 19);
                    break;
                case DesktopIcon.Document:
                    Line(g, pen, 6, 3, 14, 3, 19, 8, 19, 21, 6, 21, 6, 3);
                    Line(g, pen, 14, 3, 14, 8, 19, 8);
                    Line(g, pen, 9, 12, 16, 12); Line(g, pen, 9, 16, 16, 16);
                    break;
            }
        }

        private static void Corners(Graphics g, Pen pen)
        {
            Line(g, pen, 3, 8, 3, 3, 8, 3); Line(g, pen, 16, 3, 21, 3, 21, 8);
            Line(g, pen, 3, 16, 3, 21, 8, 21); Line(g, pen, 16, 21, 21, 21, 21, 16);
        }

        private static void Box(Graphics g, Pen pen, int x, int y, int width, int height, int radius)
        {
            using (var path = DesktopStyle.Rounded(new Rectangle(x, y, width, height), radius))
                g.DrawPath(pen, path);
        }

        private static void Dot(Graphics g, Brush ink, float x, float y) => g.FillEllipse(ink, x - 1, y - 1, 2, 2);

        private static void Line(Graphics g, Pen pen, params float[] coordinates)
        {
            var points = new PointF[coordinates.Length / 2];
            for (int i = 0; i < points.Length; i++)
                points[i] = new PointF(coordinates[i * 2], coordinates[i * 2 + 1]);
            g.DrawLines(pen, points);
        }

        private static void Mirror(Graphics g)
        {
            g.TranslateTransform(24, 0);
            g.ScaleTransform(-1, 1);
        }

        private static Icon LoadSmallAppIcon()
        {
            ExtractIconEx(typeof(DesktopIcons).Assembly.Location, 0, IntPtr.Zero, out IntPtr icon, 1);
            if (icon == IntPtr.Zero)
                return (Icon)SystemIcons.Application.Clone();
            try
            {
                using (var borrowed = Icon.FromHandle(icon))
                    return (Icon)borrowed.Clone();
            }
            finally { DestroyIcon(icon); }
        }

        [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
        private static extern uint ExtractIconEx(string file, int index, IntPtr largeIcon, out IntPtr smallIcon, uint count);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool DestroyIcon(IntPtr handle);
    }
}
