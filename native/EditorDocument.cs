using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Linq;

namespace ScreenShotToolNative
{
    internal enum EditorTool
    {
        Select, Crop, Erase, Pen, Highlight, Rectangle, Oval, Arrow, Text, Blur
    }

    internal enum EditorTransform
    {
        FlipHorizontal, FlipVertical, RotateLeft, RotateRight
    }

    internal sealed class EditorAnnotation
    {
        internal readonly EditorTool Tool;
        internal readonly PointF[] Points;
        internal readonly Color Color;
        internal readonly int Width;
        internal readonly string Text;
        internal readonly bool TextBackground;
        internal readonly Bitmap Pixels;
        internal readonly PointF TextX;
        internal readonly PointF TextY;

        internal EditorAnnotation(EditorTool tool, PointF[] points, Color color, int width,
            string text = "", bool textBackground = false, Bitmap pixels = null)
            : this(tool, points, color, width, text, textBackground, pixels,
                new PointF(1, 0), new PointF(0, 1))
        {
        }

        private EditorAnnotation(EditorTool tool, PointF[] points, Color color, int width,
            string text, bool textBackground, Bitmap pixels, PointF textX, PointF textY)
        {
            Tool = tool;
            Points = points;
            Color = color;
            Width = width;
            Text = text;
            TextBackground = textBackground;
            Pixels = pixels;
            TextX = textX;
            TextY = textY;
        }

        internal static RectangleF Box(PointF first, PointF last)
        {
            return RectangleF.FromLTRB(Math.Min(first.X, last.X), Math.Min(first.Y, last.Y),
                Math.Max(first.X, last.X), Math.Max(first.Y, last.Y));
        }

        internal EditorAnnotation WithColor(Color color)
        {
            return new EditorAnnotation(Tool, Points, color, Width, Text, TextBackground, Pixels, TextX, TextY);
        }

        internal EditorAnnotation WithText(string text, bool background)
        {
            return new EditorAnnotation(Tool, Points, Color, Width, text, background, Pixels, TextX, TextY);
        }

        internal EditorAnnotation Move(float dx, float dy)
        {
            return new EditorAnnotation(Tool, Points.Select(point => new PointF(point.X + dx, point.Y + dy)).ToArray(),
                Color, Width, Text, TextBackground, Pixels, TextX, TextY);
        }

        internal EditorAnnotation Transform(EditorTransform operation, PointF center)
        {
            PointF[] points = Points.Select(point =>
            {
                PointF vector = TransformVector(operation, new PointF(point.X - center.X, point.Y - center.Y));
                return new PointF(vector.X + center.X, vector.Y + center.Y);
            }).ToArray();
            Bitmap pixels = Pixels == null ? null : EditorPixels.Transform(Pixels, operation);
            return new EditorAnnotation(Tool, points, Color, Width, Text, TextBackground, pixels,
                TransformVector(operation, TextX), TransformVector(operation, TextY));
        }

        private static PointF TransformVector(EditorTransform operation, PointF point)
        {
            switch (operation)
            {
                case EditorTransform.FlipHorizontal: return new PointF(-point.X, point.Y);
                case EditorTransform.FlipVertical: return new PointF(point.X, -point.Y);
                case EditorTransform.RotateLeft: return new PointF(point.Y, -point.X);
                default: return new PointF(-point.Y, point.X);
            }
        }

        internal RectangleF Bounds(Graphics graphics)
        {
            if (Tool == EditorTool.Text)
            {
                RectangleF local = MeasureText(graphics);
                using (Matrix transform = GetTextTransform())
                {
                    var corners = new[]
                    {
                        new PointF(local.Left, local.Top), new PointF(local.Right, local.Top),
                        new PointF(local.Left, local.Bottom), new PointF(local.Right, local.Bottom)
                    };
                    transform.TransformPoints(corners);
                    return Extents(corners);
                }
            }

            var bounds = Extents(Points);
            if (Tool == EditorTool.Arrow)
                bounds = RectangleF.Union(bounds, Extents(ArrowHead()));
            if (Pixels == null)
                bounds.Inflate(StrokeWidth / 2f, StrokeWidth / 2f);
            return bounds;
        }

        private static RectangleF Extents(PointF[] points)
        {
            float left = points[0].X, right = left, top = points[0].Y, bottom = top;
            foreach (PointF point in points)
            {
                left = Math.Min(left, point.X);
                right = Math.Max(right, point.X);
                top = Math.Min(top, point.Y);
                bottom = Math.Max(bottom, point.Y);
            }
            return RectangleF.FromLTRB(left, top, right, bottom);
        }

        internal bool Hit(Graphics graphics, PointF point, float tolerance)
        {
            RectangleF bounds = Bounds(graphics);
            bounds.Inflate(tolerance, tolerance);
            if (!bounds.Contains(point))
                return false;
            if (Tool == EditorTool.Text || Pixels != null)
                return true;

            if (Points.Length == 1)
                return Distance(Points[0], point) <= StrokeWidth / 2 + tolerance;
            if (Tool == EditorTool.Arrow)
            {
                using (var head = new GraphicsPath())
                {
                    head.AddPolygon(ArrowHead());
                    if (head.IsVisible(point))
                        return true;
                }
            }
            using (GraphicsPath path = CreatePath())
            using (var pen = new Pen(Color.Black, StrokeWidth + tolerance * 2))
                return path.IsOutlineVisible(point, pen);
        }

        private float StrokeWidth { get { return Tool == EditorTool.Highlight ? Width * 4 : Width; } }

        internal void Draw(Graphics graphics)
        {
            if (Tool == EditorTool.Text)
            {
                DrawText(graphics);
                return;
            }

            if (Pixels != null)
            {
                RectangleF target = Box(Points[0], Points[1]);
                graphics.DrawImage(Pixels, target, new RectangleF(0, 0, Pixels.Width, Pixels.Height), GraphicsUnit.Pixel);
                return;
            }

            Color ink = Tool == EditorTool.Highlight ? Color.FromArgb(120, Color) : Color;
            using (var brush = new SolidBrush(ink))
            {
                if (Points.Length == 1)
                {
                    float radius = StrokeWidth / 2;
                    graphics.FillEllipse(brush, Points[0].X - radius, Points[0].Y - radius, StrokeWidth, StrokeWidth);
                    return;
                }

                using (GraphicsPath path = CreatePath())
                using (var pen = new Pen(brush, StrokeWidth)
                {
                    StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round
                })
                    graphics.DrawPath(pen, path);
                if (Tool == EditorTool.Arrow)
                    graphics.FillPolygon(brush, ArrowHead());
            }
        }

        private GraphicsPath CreatePath()
        {
            var path = new GraphicsPath();
            if (Tool == EditorTool.Rectangle || Tool == EditorTool.Oval)
            {
                RectangleF box = Box(Points[0], Points[1]);
                box.Width = Math.Max(0.01f, box.Width);
                box.Height = Math.Max(0.01f, box.Height);
                if (Tool == EditorTool.Rectangle)
                    path.AddRectangle(box);
                else
                    path.AddEllipse(box);
            }
            else if (Tool == EditorTool.Arrow)
            {
                PointF[] head = ArrowHead();
                var end = new PointF((head[1].X + head[2].X) / 2, (head[1].Y + head[2].Y) / 2);
                path.AddLine(Points[0], end);
            }
            else
            {
                path.AddLines(Points);
            }
            return path;
        }

        private PointF[] ArrowHead()
        {
            PointF first = Points[0], tip = Points[1];
            double angle = Math.Atan2(tip.Y - first.Y, tip.X - first.X);
            double radius = Math.Min(Width * 3 + 4, Distance(first, tip) / Math.Cos(Math.PI / 6));
            return new[]
            {
                tip,
                new PointF(tip.X - (float)(radius * Math.Cos(angle - Math.PI / 6)),
                           tip.Y - (float)(radius * Math.Sin(angle - Math.PI / 6))),
                new PointF(tip.X - (float)(radius * Math.Cos(angle + Math.PI / 6)),
                           tip.Y - (float)(radius * Math.Sin(angle + Math.PI / 6)))
            };
        }

        private static float Distance(PointF a, PointF b)
        {
            double x = a.X - b.X, y = a.Y - b.Y;
            return (float)Math.Sqrt(x * x + y * y);
        }

        private Matrix GetTextTransform()
        {
            return new Matrix(TextX.X, TextX.Y, TextY.X, TextY.Y, Points[0].X, Points[0].Y);
        }

        private RectangleF MeasureText(Graphics graphics)
        {
            using (var font = new Font("Segoe UI", Width * 4, FontStyle.Regular, GraphicsUnit.Pixel))
            using (var format = StringFormat.GenericTypographic)
            {
                SizeF size = graphics.MeasureString(Text, font, PointF.Empty, format);
                var rect = new RectangleF(PointF.Empty, size);
                if (TextBackground)
                    rect.Inflate(4, 4);
                return rect;
            }
        }

        private void DrawText(Graphics graphics)
        {
            GraphicsState state = graphics.Save();
            using (Matrix transform = GetTextTransform())
                graphics.MultiplyTransform(transform, MatrixOrder.Prepend);
            graphics.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
            if (TextBackground)
            {
                using (var background = new SolidBrush(Color))
                    graphics.FillRectangle(background, MeasureText(graphics));
            }
            Color ink = TextBackground
                ? (Color.R * 0.299 + Color.G * 0.587 + Color.B * 0.114 < 128 ? Color.White : Color.Black)
                : Color;
            using (var font = new Font("Segoe UI", Width * 4, FontStyle.Regular, GraphicsUnit.Pixel))
            using (var brush = new SolidBrush(ink))
            using (var format = StringFormat.GenericTypographic)
                graphics.DrawString(Text, font, brush, PointF.Empty, format);
            graphics.Restore(state);
        }
    }

    internal sealed class EditorDocument : IDisposable
    {
        private const int MaxUndoSteps = 200;
        private const long MaxBitmapBytes = 192L * 1024 * 1024;

        private sealed class Snapshot
        {
            internal readonly Bitmap Image;
            internal readonly EditorAnnotation[] Annotations;

            internal Snapshot(Bitmap image, EditorAnnotation[] annotations)
            {
                Image = image;
                Annotations = annotations;
            }
        }

        private readonly List<Snapshot> history = new List<Snapshot>();
        private readonly HashSet<Bitmap> owned = new HashSet<Bitmap>();
        private int position;

        internal EditorDocument(Bitmap image)
        {
            Commit(image, new EditorAnnotation[0]);
        }

        internal Bitmap Image { get { return history[position].Image; } }
        internal EditorAnnotation[] Annotations { get { return history[position].Annotations; } }
        internal int Position { get { return position; } }
        internal int LastPosition { get { return history.Count - 1; } }

        internal bool Undo()
        {
            if (position == 0)
                return false;
            position--;
            return true;
        }

        internal bool Redo()
        {
            if (position == LastPosition)
                return false;
            position++;
            return true;
        }

        internal void Commit(EditorAnnotation[] annotations)
        {
            Commit(Image, annotations);
        }

        private void Commit(Bitmap image, EditorAnnotation[] annotations)
        {
            int redoCount = history.Count - position - 1;
            if (redoCount > 0)
                history.RemoveRange(position + 1, redoCount);
            history.Add(new Snapshot(image, annotations));
            position = LastPosition;
            owned.Add(image);
            foreach (EditorAnnotation annotation in annotations)
            {
                if (annotation.Pixels != null)
                    owned.Add(annotation.Pixels);
            }

            var retained = CollectBitmaps();
            while (position > 1 && (position > MaxUndoSteps || BitmapBytes(retained) > MaxBitmapBytes))
            {
                history.RemoveAt(1);
                position--;
                retained = CollectBitmaps();
            }
            foreach (Bitmap bitmap in owned)
            {
                if (!retained.Contains(bitmap))
                    bitmap.Dispose();
            }
            owned.IntersectWith(retained);
        }

        private HashSet<Bitmap> CollectBitmaps()
        {
            var retained = new HashSet<Bitmap>();
            foreach (Snapshot snapshot in history)
            {
                retained.Add(snapshot.Image);
                foreach (EditorAnnotation annotation in snapshot.Annotations)
                    if (annotation.Pixels != null)
                        retained.Add(annotation.Pixels);
            }
            return retained;
        }

        private static long BitmapBytes(HashSet<Bitmap> bitmaps)
        {
            return bitmaps.Sum(bitmap => (long)bitmap.Width * bitmap.Height * 4);
        }

        internal void Crop(Rectangle bounds)
        {
            Bitmap image = EditorPixels.Region(Image, bounds);
            Commit(image, Annotations.Select(item => item.Move(-bounds.X, -bounds.Y)).ToArray());
        }

        internal void Erase(Rectangle bounds)
        {
            Bitmap image = EditorPixels.Region(Image, new Rectangle(Point.Empty, Image.Size));
            using (Graphics graphics = Graphics.FromImage(image))
            using (var transparent = new SolidBrush(Color.FromArgb(0)))
            {
                graphics.CompositingMode = CompositingMode.SourceCopy;
                graphics.FillRectangle(transparent, bounds);
            }
            Commit(image, Annotations);
        }

        internal void Transform(EditorTransform operation, HashSet<int> selected, Graphics graphics)
        {
            EditorAnnotation[] result = (EditorAnnotation[])Annotations.Clone();
            if (selected.Count != 0)
            {
                foreach (int index in selected)
                {
                    RectangleF bounds = result[index].Bounds(graphics);
                    var center = new PointF(bounds.X + bounds.Width / 2, bounds.Y + bounds.Height / 2);
                    result[index] = result[index].Transform(operation, center);
                }
                Commit(result);
                return;
            }

            bool rotates = operation == EditorTransform.RotateLeft || operation == EditorTransform.RotateRight;
            var oldCenter = new PointF(Image.Width / 2f, Image.Height / 2f);
            float x = rotates ? oldCenter.Y - oldCenter.X : 0;
            float y = rotates ? oldCenter.X - oldCenter.Y : 0;
            for (int index = 0; index < result.Length; index++)
                result[index] = result[index].Transform(operation, oldCenter).Move(x, y);
            Commit(EditorPixels.Transform(Image, operation), result);
        }

        internal void Draw(Graphics graphics, EditorAnnotation[] annotations, int hide = -1)
        {
            graphics.DrawImage(Image, new Rectangle(Point.Empty, Image.Size),
                new Rectangle(Point.Empty, Image.Size), GraphicsUnit.Pixel);
            DrawAnnotations(graphics, annotations, hide);
        }

        internal void DrawAnnotations(Graphics graphics, EditorAnnotation[] annotations, int hide)
        {
            graphics.SmoothingMode = SmoothingMode.AntiAlias;
            for (int index = 0; index < annotations.Length; index++)
            {
                if (index != hide)
                    annotations[index].Draw(graphics);
            }
        }

        internal Bitmap Render()
        {
            var rendered = new Bitmap(Image.Width, Image.Height, PixelFormat.Format32bppArgb);
            try
            {
                using (Graphics graphics = Graphics.FromImage(rendered))
                    Draw(graphics, Annotations);
                return rendered;
            }
            catch
            {
                rendered.Dispose();
                throw;
            }
        }

        public void Dispose()
        {
            foreach (Bitmap bitmap in owned)
                bitmap.Dispose();
            owned.Clear();
            history.Clear();
        }
    }
}
