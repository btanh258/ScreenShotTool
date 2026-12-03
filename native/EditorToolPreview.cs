using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;

namespace ScreenShotToolNative
{
    public sealed partial class EditorForm
    {
        private const string TextPreviewSample = "Aa";
        private RectangleF? textCompositionBounds;
        private SizeF textPlaceholderSize;
        private int textPlaceholderWidth;
        private bool textPlaceholderHasBackground;

        internal bool TryGetToolPreview(PointF imagePoint, out RectangleF imageBounds)
        {
            imageBounds = RectangleF.Empty;
            if (document == null || !ContainsPixel(imagePoint))
                return false;

            if (activeTool == EditorTool.Text)
            {
                int width = settings.DrawWidth;
                bool background = textBackground.Checked;
                if (textPlaceholderWidth != width || textPlaceholderHasBackground != background)
                {
                    var placeholder = new EditorAnnotation(EditorTool.Text, new[] { PointF.Empty },
                        settings.DrawColor, width, TextPreviewSample, background);
                    textPlaceholderSize = MeasureComposition(placeholder).Size;
                    textPlaceholderWidth = width;
                    textPlaceholderHasBackground = background;
                }
                imageBounds = new RectangleF(imagePoint, textPlaceholderSize);
                if (background)
                    imageBounds.Offset(-4, -4);
                return true;
            }

            if (!IsDrawingTool(activeTool))
                return false;
            float diameter = settings.DrawWidth * (activeTool == EditorTool.Highlight ? 4f : 1f);
            imageBounds = new RectangleF(imagePoint.X - diameter / 2f, imagePoint.Y - diameter / 2f,
                diameter, diameter);
            return true;
        }

        internal bool TryGetTextCompositionPreview(out RectangleF imageBounds)
        {
            imageBounds = textCompositionBounds.GetValueOrDefault();
            return textEdit != null && textCompositionBounds.HasValue;
        }

        private static RectangleF MeasureComposition(EditorAnnotation annotation)
        {
            using (var surface = new Bitmap(1, 1, PixelFormat.Format32bppArgb))
            using (Graphics pixels = Graphics.FromImage(surface))
            {
                pixels.PageUnit = GraphicsUnit.Pixel;
                pixels.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                return annotation.Bounds(pixels);
            }
        }

        private RectangleF PreviewOnCanvas(RectangleF imageBounds, bool circle)
        {
            PointF location = canvas.ToCanvas(imageBounds.Location);
            return new RectangleF(location, new SizeF(
                Math.Max(circle ? 2 : 1, imageBounds.Width * canvas.Zoom),
                Math.Max(circle ? 2 : 1, imageBounds.Height * canvas.Zoom)));
        }

        private void InvalidateCursor(PointF? imagePoint)
        {
            if (!imagePoint.HasValue || !TryGetToolPreview(imagePoint.Value, out RectangleF imageBounds))
                return;
            RectangleF damage = PreviewOnCanvas(imageBounds, activeTool != EditorTool.Text);
            damage.Inflate(4, 4);
            canvas.Invalidate(Rectangle.FromLTRB((int)Math.Floor(damage.Left), (int)Math.Floor(damage.Top),
                (int)Math.Ceiling(damage.Right), (int)Math.Ceiling(damage.Bottom)));
        }

        private void DrawToolPreview(Graphics graphics)
        {
            if (TryGetTextCompositionPreview(out RectangleF composition))
            {
                RectangleF outline = PreviewOnCanvas(composition, false);
                outline.Inflate(1, 1);
                DrawTextPreview(graphics, outline);
                return;
            }

            if (drawing || !cursorPixel.HasValue ||
                !TryGetToolPreview(cursorPixel.Value, out RectangleF bounds))
                return;

            bool circle = activeTool != EditorTool.Text;
            RectangleF preview = PreviewOnCanvas(bounds, circle);
            if (circle)
            {
                // This is the same two-tone stroke cursor used by the original freehand tools.
                PointF center = canvas.ToCanvas(cursorPixel.Value);
                preview.X = center.X - preview.Width / 2;
                preview.Y = center.Y - preview.Height / 2;
                using (var outer = new Pen(Color.FromArgb(205, Color.Black)))
                using (var inner = new Pen(Color.FromArgb(210, Color.White)))
                {
                    graphics.DrawEllipse(outer, preview);
                    preview.Inflate(1, 1);
                    graphics.DrawEllipse(inner, preview);
                }
            }
            else
            {
                DrawTextPreview(graphics, preview);
                float baseline = preview.Top + preview.Height * .75f;
                if (preview.Width > 4 && preview.Height > 4)
                {
                    using (var guide = new Pen(accent) { DashStyle = DashStyle.Dot })
                        graphics.DrawLine(guide, preview.Left + 2, baseline, preview.Right - 2, baseline);
                }
            }
        }

        private void DrawTextPreview(Graphics graphics, RectangleF outline)
        {
            using (var contrast = new Pen(dark ? Color.FromArgb(230, Color.Black) :
                Color.FromArgb(232, Color.White), 3))
            using (var edge = new Pen(accent) { DashStyle = DashStyle.Dash })
            {
                DrawBox(graphics, contrast, outline);
                DrawBox(graphics, edge, outline);
            }
        }
    }
}
