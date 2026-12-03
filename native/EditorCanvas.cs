using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Linq;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    public sealed partial class EditorForm
    {
        private PointF? cursorPixel;
        private Rectangle crop;
        private bool drawing;
        private bool marquee;
        private bool moving;
        private bool additiveSelection;
        private bool? horizontalLock;
        private PointF start;
        private PointF end;
        private EditorAnnotation[] movementPreview;
        private readonly List<PointF> stroke = new List<PointF>();
        private TextBox textEdit;
        private EditorAnnotation pendingText;
        private int textIndex = -1;

        private void DrawWorkspace(Graphics graphics, Rectangle view, PointF origin, float zoom)
        {
            if (document == null || view.Width <= 0 || view.Height <= 0)
                return;
            var imageArea = new RectangleF(origin.X, origin.Y,
                document.Image.Width * zoom, document.Image.Height * zoom);
            graphics.SetClip(view, CombineMode.Intersect);
            using (var outline = new Pen(border))
                graphics.DrawRectangle(outline, imageArea.X - 1, imageArea.Y - 1,
                    imageArea.Width + 1, imageArea.Height + 1);

            GraphicsState state = graphics.Save();
            graphics.SetClip(imageArea, CombineMode.Intersect);
            Color light = dark ? Color.FromArgb(80, 71, 66) : Color.FromArgb(249, 245, 241);
            Color shade = dark ? Color.FromArgb(66, 59, 56) : Color.FromArgb(220, 213, 207);
            using (var checkers = new HatchBrush(HatchStyle.LargeCheckerBoard, shade, light))
                graphics.FillRectangle(checkers, graphics.VisibleClipBounds);

            Bitmap scaledBase = canvas.GetScaledBase(document.Image);
            if (scaledBase != null)
                graphics.DrawImageUnscaled(scaledBase, (int)origin.X, (int)origin.Y);
            graphics.TranslateTransform(origin.X, origin.Y);
            graphics.ScaleTransform(zoom, zoom);
            graphics.PixelOffsetMode = PixelOffsetMode.Half;
            graphics.InterpolationMode = zoom >= 1 ? InterpolationMode.NearestNeighbor : InterpolationMode.HighQualityBilinear;

            EditorAnnotation[] annotations = movementPreview ?? document.Annotations;
            int textBeingEdited = textEdit == null ? -1 : textIndex;
            if (scaledBase == null)
                document.Draw(graphics, annotations, textBeingEdited);
            else
                document.DrawAnnotations(graphics, annotations, textBeingEdited);
            if (drawing && IsDrawingTool(activeTool))
                CreateStroke().Draw(graphics);

            using (var selectionPen = new Pen(accent, 1.3f / zoom) { DashStyle = DashStyle.Dash })
            {
                foreach (int index in selected)
                {
                    RectangleF bounds = annotations[index].Bounds(graphics);
                    bounds.Inflate(3 / zoom, 3 / zoom);
                    DrawBox(graphics, selectionPen, bounds);
                }
                if (!crop.IsEmpty)
                    DrawBox(graphics, selectionPen, crop);
                if (drawing && (marquee || IsRegionTool(activeTool)))
                    DrawBox(graphics, selectionPen, EditorAnnotation.Box(start, end));
            }
            graphics.Restore(state);
            DrawToolPreview(graphics);
        }

        private static void DrawBox(Graphics graphics, Pen pen, RectangleF rectangle)
        {
            graphics.DrawRectangle(pen, rectangle.X, rectangle.Y, rectangle.Width, rectangle.Height);
        }

        private void CanvasPress(Point location)
        {
            CommitText();
            if (drawerVisible)
                ToggleInspector();
            PointF point = canvas.ToImage(location);
            if (activeTool == EditorTool.Select)
            {
                int hit = FindAnnotation(point);
                additiveSelection = (ModifierKeys & Keys.Control) != 0;
                if (hit >= 0)
                {
                    if (additiveSelection)
                    {
                        if (!selected.Add(hit))
                            selected.Remove(hit);
                    }
                    else if (!selected.Contains(hit))
                    {
                        selected.Clear();
                        selected.Add(hit);
                    }
                    moving = selected.Contains(hit);
                }
                else
                {
                    if (!additiveSelection)
                        selected.Clear();
                    marquee = true;
                }
                UpdateTextToggle();
            }
            else
            {
                if (!ContainsPixel(point))
                    return;
                if (activeTool == EditorTool.Text)
                {
                    BeginText(new EditorAnnotation(EditorTool.Text, new[] { point },
                        settings.DrawColor, settings.DrawWidth, "", textBackground.Checked), -1);
                    return;
                }
                crop = Rectangle.Empty;
                if (activeTool == EditorTool.Pen || activeTool == EditorTool.Highlight)
                    stroke.Add(point);
            }
            start = end = point;
            drawing = true;
            canvas.Capture = true;
            canvas.Invalidate();
            RefreshMetrics();
        }

        private void CanvasMove(Point location)
        {
            PointF? previousCursor = cursorPixel;
            PointF point = canvas.ToImage(location);
            cursorPixel = ContainsPixel(point) ? (PointF?)point : null;
            if (!drawing)
            {
                RefreshMetrics();
                // Freehand tools display a diameter indicator next to the pointer.
                InvalidateCursor(previousCursor);
                InvalidateCursor(cursorPixel);
                return;
            }

            end = Constrain(point);
            if (stroke.Count > 0 && (Math.Abs(end.X - stroke[stroke.Count - 1].X) > 0.2f ||
                Math.Abs(end.Y - stroke[stroke.Count - 1].Y) > 0.2f))
                stroke.Add(end);

            if (moving)
            {
                movementPreview = (EditorAnnotation[])document.Annotations.Clone();
                foreach (int index in selected)
                    movementPreview[index] = document.Annotations[index].Move(end.X - start.X, end.Y - start.Y);
            }
            canvas.Invalidate();
            RefreshMetrics();
        }

        private PointF Constrain(PointF point)
        {
            if ((ModifierKeys & Keys.Shift) == 0)
            {
                horizontalLock = null;
                return point;
            }
            float x = point.X - start.X, y = point.Y - start.Y;
            if (activeTool == EditorTool.Oval)
            {
                float side = Math.Max(Math.Abs(x), Math.Abs(y));
                return new PointF(start.X + (x < 0 ? -side : side), start.Y + (y < 0 ? -side : side));
            }
            if (marquee || IsRegionTool(activeTool) || activeTool == EditorTool.Rectangle)
                return point;
            if (!horizontalLock.HasValue)
                horizontalLock = Math.Abs(x) >= Math.Abs(y);
            return horizontalLock.Value ? new PointF(point.X, start.Y) : new PointF(start.X, point.Y);
        }

        private void CanvasRelease(Point location)
        {
            if (!drawing)
                return;
            CanvasMove(location);
            if (marquee)
            {
                RectangleF area = EditorAnnotation.Box(start, end);
                using (Graphics graphics = canvas.CreateGraphics())
                {
                    for (int index = 0; index < document.Annotations.Length; index++)
                        if (area.Contains(document.Annotations[index].Bounds(graphics)))
                            selected.Add(index);
                }
                UpdateTextToggle();
            }
            else if (moving && movementPreview != null && (Math.Abs(end.X - start.X) > 0.2f || Math.Abs(end.Y - start.Y) > 0.2f))
            {
                document.Commit(movementPreview);
            }
            else if (IsDrawingTool(activeTool) && (stroke.Count > 0 || start != end))
            {
                AddAnnotation(CreateStroke());
            }
            else if (IsRegionTool(activeTool))
            {
                Rectangle imageArea = new Rectangle(Point.Empty, document.Image.Size);
                Rectangle region = Rectangle.Intersect(imageArea, Rectangle.Round(EditorAnnotation.Box(start, end)));
                if (region.Width > 5 && region.Height > 5)
                    FinishRegion(region);
            }
            CancelGesture();
            RefreshDocument();
        }

        private void FinishRegion(Rectangle region)
        {
            switch (activeTool)
            {
                case EditorTool.Crop:
                    crop = region;
                    break;
                case EditorTool.Erase:
                    document.Erase(region);
                    selected.Clear();
                    break;
                case EditorTool.Blur:
                    using (Bitmap rendered = document.Render())
                    {
                        Bitmap blurred = EditorPixels.Blur(rendered, region);
                        AddAnnotation(new EditorAnnotation(EditorTool.Blur,
                            new[] { (PointF)region.Location, new PointF(region.Right, region.Bottom) },
                            settings.DrawColor, settings.DrawWidth, pixels: blurred));
                    }
                    break;
            }
        }

        private static bool IsDrawingTool(EditorTool tool)
        {
            return tool == EditorTool.Pen || tool == EditorTool.Highlight || tool == EditorTool.Rectangle ||
                tool == EditorTool.Oval || tool == EditorTool.Arrow;
        }

        private static bool IsRegionTool(EditorTool tool)
        {
            return tool == EditorTool.Crop || tool == EditorTool.Erase || tool == EditorTool.Blur;
        }

        private EditorAnnotation CreateStroke()
        {
            PointF[] points = activeTool == EditorTool.Pen || activeTool == EditorTool.Highlight
                ? stroke.ToArray() : new[] { start, end };
            return new EditorAnnotation(activeTool, points, settings.DrawColor, settings.DrawWidth);
        }

        private bool ContainsPixel(PointF point)
        {
            return point.X >= 0 && point.Y >= 0 && point.X < document.Image.Width && point.Y < document.Image.Height;
        }

        private void AddAnnotation(EditorAnnotation annotation)
        {
            var items = new EditorAnnotation[document.Annotations.Length + 1];
            Array.Copy(document.Annotations, items, items.Length - 1);
            items[items.Length - 1] = annotation;
            document.Commit(items);
        }

        private void CancelGesture()
        {
            drawing = marquee = moving = false;
            horizontalLock = null;
            stroke.Clear();
            movementPreview = null;
            canvas.Capture = false;
            canvas.Invalidate();
        }

        private int FindAnnotation(PointF point)
        {
            if (!ContainsPixel(point))
                return -1;
            using (Graphics graphics = canvas.CreateGraphics())
            {
                EditorAnnotation[] annotations = document.Annotations;
                for (int index = annotations.Length - 1; index >= 0; index--)
                    if (annotations[index].Hit(graphics, point, 5 / canvas.Zoom))
                        return index;
            }
            return -1;
        }

        private void CanvasDoubleClick(Point location)
        {
            if (activeTool != EditorTool.Select || (editTextKey != null && editTextKey.Key != Keys.None))
                return;
            int index = FindAnnotation(canvas.ToImage(location));
            if (index >= 0 && document.Annotations[index].Tool == EditorTool.Text)
            {
                CancelGesture();
                BeginText(document.Annotations[index], index);
            }
        }

        private void EditSelectedText()
        {
            int index = selected.Where(item => document.Annotations[item].Tool == EditorTool.Text)
                .DefaultIfEmpty(-1).First();
            if (index >= 0)
                BeginText(document.Annotations[index], index);
        }

        private void UpdateTextToggle()
        {
            int index = selected.Where(item => document.Annotations[item].Tool == EditorTool.Text)
                .DefaultIfEmpty(-1).First();
            if (index < 0 || textBackground.Checked == document.Annotations[index].TextBackground)
                return;
            syncingControls = true;
            try { textBackground.Checked = document.Annotations[index].TextBackground; }
            finally { syncingControls = false; }
        }

        private void BeginText(EditorAnnotation annotation, int index)
        {
            CommitText();
            pendingText = annotation;
            textIndex = index;
            var font = new Font("Segoe UI", Math.Max(10, Math.Min(60, annotation.Width * 4 * canvas.Zoom)),
                FontStyle.Regular, GraphicsUnit.Pixel);
            textEdit = new TextBox { Text = annotation.Text, Font = font };
            textEdit.Disposed += (sender, args) => font.Dispose();
            textEdit.TextChanged += (sender, args) => RefreshTextPreview();
            canvas.Controls.Add(textEdit);
            StyleTextInput();
            RefreshTextPreview();
            textEdit.BringToFront();
            textEdit.Focus();
            textEdit.SelectAll();
        }

        private void StyleTextInput()
        {
            Color ink = pendingText.Color;
            textEdit.ForeColor = pendingText.TextBackground
                ? (ink.R * 0.299 + ink.G * 0.587 + ink.B * 0.114 < 128 ? Color.White : Color.Black)
                : ink;
            textEdit.BackColor = pendingText.TextBackground ? ink : chrome;
        }

        private void RefreshTextPreview()
        {
            string value = textEdit.Text.Trim();
            textCompositionBounds = MeasureComposition(pendingText.WithText(
                value.Length == 0 ? TextPreviewSample : value, pendingText.TextBackground));
            PositionTextInput();
            canvas.Invalidate();
        }

        private void PositionTextInput()
        {
            if (textEdit == null)
                return;
            PointF origin = canvas.ToCanvas(pendingText.Points[0]);
            int x = Math.Max(0, Math.Min(canvas.View.Right - 62, (int)origin.X));
            int y = Math.Max(0, Math.Min(canvas.View.Bottom - textEdit.Height, (int)origin.Y));
            if (TryGetTextCompositionPreview(out RectangleF imageBounds))
            {
                var outline = Rectangle.Ceiling(PreviewOnCanvas(imageBounds, false));
                int gap = ScalePixels(5);
                int below = outline.Bottom + gap;
                int above = outline.Top - gap - textEdit.Height;
                if (below + textEdit.Height <= canvas.View.Bottom)
                    y = Math.Max(0, below);
                else if (above >= canvas.View.Top)
                    y = above;
            }
            int textWidth = TextRenderer.MeasureText(textEdit.Text, textEdit.Font).Width + 20;
            textEdit.SetBounds(x, y, Math.Min(Math.Max(62, canvas.View.Right - x), Math.Max(152, textWidth)), textEdit.Height);
        }

        private void CommitText()
        {
            if (textEdit == null)
                return;
            string value = textEdit.Text.Trim();
            int index = textIndex;
            EditorAnnotation annotation = pendingText;
            CancelText();
            if (index < 0)
            {
                if (value.Length > 0)
                    AddAnnotation(annotation.WithText(value, annotation.TextBackground));
            }
            else if (value.Length == 0)
            {
                document.Commit(document.Annotations.Where((item, id) => id != index).ToArray());
                selected.Clear();
            }
            else if (!string.Equals(document.Annotations[index].Text, value, StringComparison.Ordinal) ||
                document.Annotations[index].TextBackground != annotation.TextBackground)
            {
                var changed = (EditorAnnotation[])document.Annotations.Clone();
                changed[index] = annotation.WithText(value, annotation.TextBackground);
                document.Commit(changed);
            }
            RefreshDocument();
        }

        private void CancelText()
        {
            if (textEdit == null)
                return;
            TextBox input = textEdit;
            textEdit = null;
            textIndex = -1;
            pendingText = null;
            textCompositionBounds = null;
            input.Dispose();
            canvas.Invalidate();
        }

        private sealed class EditorCanvas : Control
        {
            private readonly EditorForm editor;
            private readonly HScrollBar horizontal = new HScrollBar();
            private readonly VScrollBar vertical = new VScrollBar();
            private float zoom = 1f;
            private bool fit = true;
            private bool updatingView;
            private bool showHorizontal, showVertical;
            private Point? pan;
            private Point panStart;
            private Bitmap scaledBase;
            private Bitmap scaledSource;

            internal EditorCanvas(EditorForm editor)
            {
                this.editor = editor;
                Name = "Canvas";
                AccessibleName = "Khung chỉnh sửa ảnh";
                SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                    ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw | ControlStyles.Selectable |
                    ControlStyles.StandardClick | ControlStyles.StandardDoubleClick, true);
                TabStop = true;
                Controls.Add(horizontal);
                Controls.Add(vertical);
                horizontal.ValueChanged += (sender, args) => ScrollChanged();
                vertical.ValueChanged += (sender, args) => ScrollChanged();
            }

            internal float Zoom { get { return zoom; } }
            internal Rectangle View
            {
                get
                {
                    return new Rectangle(0, 0, Math.Max(0, Width - (showVertical ? SystemInformation.VerticalScrollBarWidth : 0)),
                        Math.Max(0, Height - (showHorizontal ? SystemInformation.HorizontalScrollBarHeight : 0)));
                }
            }

            private PointF Origin
            {
                get
                {
                    Size image = editor.document.Image.Size;
                    Rectangle view = View;
                    float x = (float)Math.Round(Math.Max(8, (view.Width - image.Width * zoom) / 2)) - horizontal.Value;
                    float y = (float)Math.Round(Math.Max(8, (view.Height - image.Height * zoom) / 2)) - vertical.Value;
                    return new PointF(x, y);
                }
            }

            internal PointF ToImage(Point location)
            {
                PointF origin = Origin;
                return new PointF((location.X - origin.X) / zoom, (location.Y - origin.Y) / zoom);
            }

            internal PointF ToCanvas(PointF point)
            {
                PointF origin = Origin;
                return new PointF(origin.X + point.X * zoom, origin.Y + point.Y * zoom);
            }

            protected override void OnResize(EventArgs args)
            {
                base.OnResize(args);
                if (horizontal == null || vertical == null || editor == null || editor.document == null)
                    return;
                RefreshView();
                if (editor.canvas != null)
                    editor.RefreshMetrics();
            }

            internal void RefreshView()
            {
                if (updatingView)
                    return;
                updatingView = true;
                try
                {
                    Size size = editor.document.Image.Size;
                    if (fit)
                    {
                        zoom = Math.Max(0.001f, Math.Min(1f,
                            Math.Min((Width - 16f) / size.Width, (Height - 16f) / size.Height)));
                    }
                    int contentWidth = (int)Math.Ceiling(size.Width * zoom) + 16;
                    int contentHeight = (int)Math.Ceiling(size.Height * zoom) + 16;
                    showHorizontal = !fit && contentWidth > Width;
                    showVertical = !fit && contentHeight > View.Height;
                    showHorizontal = !fit && contentWidth > View.Width;
                    Rectangle viewport = View;
                    horizontal.SetBounds(0, viewport.Height, viewport.Width, SystemInformation.HorizontalScrollBarHeight);
                    vertical.SetBounds(viewport.Width, 0, SystemInformation.VerticalScrollBarWidth, viewport.Height);
                    UpdateScrollRange(horizontal, contentWidth, viewport.Width);
                    UpdateScrollRange(vertical, contentHeight, viewport.Height);
                    horizontal.Visible = showHorizontal;
                    vertical.Visible = showVertical;
                }
                finally
                {
                    updatingView = false;
                }
                ScrollChanged();
            }

            private static void UpdateScrollRange(ScrollBar bar, int content, int viewport)
            {
                int current = bar.Value;
                bar.LargeChange = Math.Max(1, viewport);
                bar.SmallChange = 24;
                bar.Maximum = Math.Max(content, viewport) - 1;
                bar.Enabled = content > viewport;
                SetScroll(bar, current);
            }

            private static void SetScroll(ScrollBar bar, int value)
            {
                int maximum = Math.Max(0, bar.Maximum - bar.LargeChange + 1);
                int clamped = Math.Max(0, Math.Min(value, maximum));
                if (bar.Value != clamped)
                    bar.Value = clamped;
            }

            private void ScrollChanged()
            {
                if (!updatingView)
                {
                    editor.PositionTextInput();
                    Invalidate();
                }
            }

            internal void Fit()
            {
                fit = true;
                SetScroll(horizontal, 0);
                SetScroll(vertical, 0);
                RefreshView();
                editor.RefreshMetrics();
            }

            internal void ChangeZoom(float amount)
            {
                SetZoom(zoom * amount);
            }

            internal void SetZoom(float value)
            {
                SetZoom(value, new Point(View.Width / 2, View.Height / 2));
            }

            private void SetZoom(float value, Point anchor)
            {
                PointF pixel = ToImage(anchor);
                fit = false;
                zoom = Math.Max(0.025f, Math.Min(8, value));
                RefreshView();
                SetScroll(horizontal, (int)Math.Round(pixel.X * zoom + 8 - anchor.X));
                SetScroll(vertical, (int)Math.Round(pixel.Y * zoom + 8 - anchor.Y));
                editor.RefreshMetrics();
            }

            internal Bitmap GetScaledBase(Bitmap source)
            {
                const int maxCachedPixels = 2 * 1024 * 1024;
                int width = Math.Max(1, (int)Math.Round(source.Width * zoom));
                int height = Math.Max(1, (int)Math.Round(source.Height * zoom));
                if (zoom >= 1 || (long)width * height > maxCachedPixels)
                {
                    ClearScaledBase();
                    return null;
                }
                if (scaledBase != null && ReferenceEquals(scaledSource, source) &&
                    scaledBase.Width == width && scaledBase.Height == height)
                    return scaledBase;

                ClearScaledBase();
                scaledBase = new Bitmap(width, height, PixelFormat.Format32bppPArgb);
                using (Graphics graphics = Graphics.FromImage(scaledBase))
                {
                    graphics.CompositingMode = CompositingMode.SourceCopy;
                    graphics.InterpolationMode = InterpolationMode.HighQualityBilinear;
                    graphics.PixelOffsetMode = PixelOffsetMode.Half;
                    graphics.DrawImage(source, new Rectangle(0, 0, width, height),
                        new Rectangle(0, 0, source.Width, source.Height), GraphicsUnit.Pixel);
                }
                scaledSource = source;
                return scaledBase;
            }

            private void ClearScaledBase()
            {
                scaledBase?.Dispose();
                scaledBase = null;
                scaledSource = null;
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing)
                    ClearScaledBase();
                base.Dispose(disposing);
            }

            protected override void OnPaint(PaintEventArgs args)
            {
                base.OnPaint(args);
                if (editor.document != null)
                    editor.DrawWorkspace(args.Graphics, View, Origin, zoom);
            }

            protected override void OnMouseDown(MouseEventArgs args)
            {
                base.OnMouseDown(args);
                Focus();
                if (args.Button == MouseButtons.Left && args.Clicks < 2)
                    editor.CanvasPress(args.Location);
                else if (args.Button == MouseButtons.Middle)
                {
                    pan = args.Location;
                    panStart = new Point(horizontal.Value, vertical.Value);
                    Capture = true;
                    Cursor = Cursors.Hand;
                }
            }

            protected override void OnMouseMove(MouseEventArgs args)
            {
                base.OnMouseMove(args);
                if (pan.HasValue)
                {
                    SetScroll(horizontal, panStart.X + pan.Value.X - args.X);
                    SetScroll(vertical, panStart.Y + pan.Value.Y - args.Y);
                }
                else
                {
                    editor.CanvasMove(args.Location);
                }
            }

            protected override void OnMouseUp(MouseEventArgs args)
            {
                base.OnMouseUp(args);
                if (args.Button == MouseButtons.Left)
                    editor.CanvasRelease(args.Location);
                else if (args.Button == MouseButtons.Middle && pan.HasValue)
                {
                    pan = null;
                    Capture = false;
                    Cursor = editor.activeTool == EditorTool.Select ? Cursors.Default : Cursors.Cross;
                }
            }

            protected override void OnMouseCaptureChanged(EventArgs args)
            {
                base.OnMouseCaptureChanged(args);
                if (!Capture)
                {
                    if (editor.drawing)
                        editor.CancelGesture();
                    if (pan.HasValue)
                    {
                        pan = null;
                        Cursor = editor.activeTool == EditorTool.Select ? Cursors.Default : Cursors.Cross;
                    }
                }
            }

            protected override void OnMouseLeave(EventArgs args)
            {
                base.OnMouseLeave(args);
                editor.InvalidateCursor(editor.cursorPixel);
                editor.cursorPixel = null;
                editor.RefreshMetrics();
            }

            protected override void OnMouseDoubleClick(MouseEventArgs args)
            {
                base.OnMouseDoubleClick(args);
                if (args.Button == MouseButtons.Left)
                    editor.CanvasDoubleClick(args.Location);
            }

            protected override void OnMouseWheel(MouseEventArgs args)
            {
                base.OnMouseWheel(args);
                if ((ModifierKeys & Keys.Control) != 0)
                    SetZoom(zoom * (args.Delta > 0 ? 1.1f : 0.9f), args.Location);
                else
                    editor.ChangeWidth(editor.settings.DrawWidth + Math.Sign(args.Delta));
            }
        }
    }
}
