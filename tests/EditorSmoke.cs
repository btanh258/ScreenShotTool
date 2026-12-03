using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace ScreenShotToolNative
{
    internal static class EditorSmoke
    {
        private const BindingFlags PrivateInstance = BindingFlags.Instance | BindingFlags.NonPublic;

        [STAThread]
        private static int Main()
        {
            string testData = Path.Combine(Path.GetTempPath(), "ScreenShotTool-editor-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(testData);
            string originalAppData = Environment.GetEnvironmentVariable("APPDATA");
            Environment.SetEnvironmentVariable("APPDATA", testData);
            try
            {
                Application.SetUnhandledExceptionMode(UnhandledExceptionMode.ThrowException);
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                VerifyDocumentHistory();
                VerifyImageFormats(testData);
                VerifyEditorControls();
                string artifactDirectory = Environment.GetEnvironmentVariable("SCREENSHOTTOOL_EDITOR_SMOKE_ARTIFACTS");
                VerifyVisualPreviews(artifactDirectory);
                VerifyLargeImagePaint(artifactDirectory);
                Console.WriteLine("Native editor smoke passed: history, transforms, four image formats, layout, editing controls, and visual previews.");
                return 0;
            }
            catch (Exception error)
            {
                Console.Error.WriteLine(error);
                return 1;
            }
            finally
            {
                Environment.SetEnvironmentVariable("APPDATA", originalAppData);
                Directory.Delete(testData, true);
            }
        }

        private static void VerifyDocumentHistory()
        {
            Bitmap original = Blank(128, 96);
            using (var document = new EditorDocument(original))
            {
                for (int index = 0; index < 220; index++)
                {
                    document.Commit(new[] { new EditorAnnotation(EditorTool.Pen,
                        new[] { new PointF(index, 12) }, Color.Red, 4) });
                    Check(ReferenceEquals(document.Image, original), "An annotation edit copied the base image.");
                }
                Check(document.Position == 200, "The undo step limit was not enforced.");
                while (document.Undo()) { }
                Check(document.Annotations.Length == 0 && ReferenceEquals(document.Image, original),
                    "Undo did not retain the first state.");
                Check(document.Redo(), "Redo could not restore an annotation.");

                document.Commit(new[] { new EditorAnnotation(EditorTool.Pen,
                    new[] { new PointF(22, 34) }, Color.Red, 5) });
                Check(!document.Redo(), "An edit after Undo did not clear the redo branch.");
                document.Erase(new Rectangle(12, 24, 20, 20));
                Check(document.Image.GetPixel(22, 34).A == 0, "Erase left base pixels opaque.");
                using (Bitmap composite = document.Render())
                    Check(composite.GetPixel(22, 34).R == 255 && composite.GetPixel(22, 34).G < 40,
                        "Erase removed an editable annotation.");

                document.Crop(new Rectangle(10, 20, 100, 64));
                Check(document.Image.Size == new Size(100, 64) &&
                    document.Annotations[0].Points[0] == new PointF(12, 14), "Crop did not translate annotations.");
                using (Graphics graphics = Graphics.FromImage(original))
                    document.Transform(EditorTransform.RotateRight, new HashSet<int>(), graphics);
                Check(document.Image.Size == new Size(64, 100) &&
                    document.Annotations[0].Points[0] == new PointF(50, 12),
                    "Image rotation did not transform annotations.");
            }
        }

        private static void VerifyImageFormats(string directory)
        {
            // An animated 20×21 WebP with a red first frame and a blue second frame.
            const string animatedWebP = "UklGRuQAAABXRUJQVlA4WAoAAAACAAAAEwAAFAAAQU5JTQYAAAAAAAAAAQBBTk1GXAAAAAAAAAAAABMAABQAAGQAAAJWUDggRAAAALADAJ0BKhQAFQA+bTSWR6QjIiEoCACADYllAMkCgH4AAtaQY7UAAP7wm0P/yC5YXXI1//ID/kB/yA//kB/+m9mp84AAQU5NRlQAAAAAAAAAAAATAAAUAABkAAAAVlA4IDwAAADUAgCdASoUABUAPm00lkeCgIAAANiWUAdgAExQ4dowAP75Hdv//kB//kB//kB//ID//iF3shz/9P4AAAA=";
            string animationPath = Path.Combine(directory, "animation.webp");
            File.WriteAllBytes(animationPath, Convert.FromBase64String(animatedWebP));
            using (Bitmap decoded = EditorImageFiles.Load(animationPath))
            {
                Color firstFrame = decoded.GetPixel(2, 2);
                Check(decoded.Size == new Size(20, 21) && firstFrame.R >= 240 && firstFrame.B < 16,
                    "Opening an animated WebP did not import its first frame.");
            }

            using (var original = new Bitmap(31, 19, PixelFormat.Format32bppArgb))
            {
                Color color = Color.FromArgb(159, 242, 60, 12);
                original.SetPixel(13, 8, color);
                foreach (string extension in new[] { "png", "webp", "jpg", "bmp" })
                {
                    string path = Path.Combine(directory, "roundtrip." + extension);
                    EditorImageFiles.Save(original, path);
                    EditorImageFiles.Save(original, path);
                    using (Bitmap decoded = EditorImageFiles.Load(path))
                    {
                        Check(decoded.Size == original.Size, extension + " changed the image dimensions.");
                        if (extension == "png" || extension == "webp")
                        {
                            Check(decoded.GetPixel(0, 0).A == 0, extension + " lost transparency.");
                            Color roundTrip = decoded.GetPixel(13, 8);
                            Check(roundTrip.A == color.A && Math.Abs(roundTrip.R - color.R) <= 2 &&
                                Math.Abs(roundTrip.G - color.G) <= 2 && Math.Abs(roundTrip.B - color.B) <= 2,
                                extension + " lost visible image data.");
                        }
                        else
                        {
                            Color background = decoded.GetPixel(0, 0);
                            Check(background.A == 255 && background.R >= 245 && background.G >= 245 &&
                                background.B >= 245, extension + " did not flatten over white.");
                        }
                    }
                }
            }
        }

        private static void VerifyEditorControls()
        {
            var settings = new AppSettings { Theme = "light", DrawColor = Color.Red, DrawWidth = 4 };
            using (var editor = new EditorForm(Blank(226, 178), settings)
            {
                WindowState = FormWindowState.Normal, ClientSize = new Size(880, 655), Opacity = 0, ShowInTaskbar = false
            })
            {
                editor.Show();
                ResizeForLayoutTest(editor, 880, 655);
                Control inspector = editor.Controls.Find("Inspector", true).Single();
                Control canvas = editor.Controls.Find("Canvas", true).Single();
                Check(!inspector.Visible, "The narrow editor opened with a drawer covering the image.");
                Button toggle = FindButton(editor, "Bảng thuộc tính");
                toggle.PerformClick();
                Check(inspector.Visible, "The narrow inspector could not be opened.");
                VerifyLargeControls(editor, (Panel)inspector);
                Check(TriggerKey(editor, Keys.Escape) && !inspector.Visible, "Escape did not close the narrow drawer.");
                ResizeForLayoutTest(editor, 1350, 735);
                Check(inspector.Visible && inspector.Left >= canvas.Right,
                    $"Wide inspector not docked at {editor.ClientSize}, DPI {editor.DeviceDpi}, " +
                    $"workspace {canvas.Parent.ClientSize}, canvas {canvas.Bounds}, inspector {inspector.Bounds}, " +
                    $"visible {inspector.Visible}.");
                VerifyStrokeField(editor, settings);

                var document = (EditorDocument)typeof(EditorForm).GetField("document", PrivateInstance).GetValue(editor);
                Point origin = ToCanvas(canvas, new PointF(20, 20));
                TriggerKey(editor, Keys.D4);
                Drag(canvas, origin, origin);
                Check(document.Annotations.Length == 1 && document.Annotations[0].Tool == EditorTool.Pen,
                    "The pen shortcut and a click did not create a dot.");
                Point end = ToCanvas(canvas, new PointF(48, 57));
                TriggerKey(editor, Keys.D5);
                Drag(canvas, end, end);
                Check(document.Annotations.Length == 2 && document.Annotations[1].Tool == EditorTool.Highlight,
                    "The highlighter shortcut and a click did not create a dot.");
                TriggerKey(editor, Keys.D9);
                Point label = ToCanvas(canvas, new PointF(84, 32));
                Drag(canvas, label, label);
                var input = canvas.Controls.OfType<TextBox>().Single();
                input.Text = "Chú thích";
                var background = (DesktopToggleButton)FindButton(editor, "Tô nền chữ");
                background.PerformClick();
                Check(background.Checked && background.AccessibilityObject.Role == AccessibleRole.CheckButton &&
                    (background.AccessibilityObject.State & AccessibleStates.Checked) != 0 &&
                    input.BackColor.ToArgb() == settings.DrawColor.ToArgb(),
                    "The full-width text toggle did not update the composing text or report its checked state.");
                TriggerKey(editor, Keys.Enter);
                Check(document.Annotations[2].Text == "Chú thích" && document.Annotations[2].TextBackground,
                    "Enter did not commit the text with its background.");

                TriggerKey(editor, Keys.D1);
                Check(TriggerKey(editor, Keys.Control | Keys.A) && TriggerKey(editor, Keys.Shift | Keys.Right),
                    "Selection shortcuts were not handled.");
                Check(document.Annotations[0].Points[0] == new PointF(30, 20), "Shift+arrow did not move a selection ten pixels.");
                Check(TriggerKey(editor, Keys.Control | Keys.Z) &&
                    document.Annotations[0].Points[0] == new PointF(20, 20), "Editor Undo did not restore position.");
                Check(TriggerKey(editor, Keys.Control | Keys.Y) &&
                    document.Annotations[0].Points[0] == new PointF(30, 20), "Editor Redo did not restore position.");

                var onScreen = new Bitmap(canvas.Width, canvas.Height);
                using (onScreen)
                {
                    canvas.DrawToBitmap(onScreen, new Rectangle(Point.Empty, onScreen.Size));
                    Check(onScreen.GetPixel(2, 2).ToArgb() == canvas.BackColor.ToArgb(),
                        "WinForms failed to paint the canvas background.");
                    Point firstDot = ToCanvas(canvas, document.Annotations[0].Points[0]);
                    Check(onScreen.GetPixel(firstDot.X, firstDot.Y).G < 40, "WinForms failed to paint the pen dot.");
                }
                Color light = editor.BackColor;
                settings.Theme = "dark";
                settings.Save();
                Check(light != editor.BackColor && document.Annotations.Length == 3,
                    "Switching themes did not recolor the live editor while preserving edits.");
                TriggerKey(editor, Keys.Control | Keys.A);
                background.PerformClick();
                Check(!background.Checked && !document.Annotations[2].TextBackground &&
                    (background.AccessibilityObject.State & AccessibleStates.Checked) == 0,
                    "Turning off the background did not update the selected text.");
                Check(TriggerKey(editor, Keys.Control | Keys.Z) && document.Annotations[2].TextBackground,
                    "Undo did not restore the selected text background.");
                TriggerKey(editor, Keys.D2);
                Drag(canvas, ToCanvas(canvas, new PointF(12, 12)), ToCanvas(canvas, new PointF(201, 144)));
                Check(document.Image.Width == 226, "A crop was applied before confirmation.");
                Check(TriggerKey(editor, Keys.Enter) && document.Image.Size == new Size(189, 132),
                    "Enter did not apply the selected crop.");
            }
        }

        private static void VerifyLargeControls(EditorForm editor, Panel inspector)
        {
            float scale = editor.DeviceDpi / 96f;
            var rail = (Panel)editor.Controls.Find("ToolRail", true).Single();
            var ordered = rail.Controls.OfType<FlowLayoutPanel>().Single().Controls.OfType<Button>().ToArray();
            Check(ordered.Length == 11 && ordered.All(button => button.Width >= 124 * scale && button.Height >= 41 * scale &&
                button.Left == ordered[0].Left && button.Right == ordered[0].Right),
                "Tool buttons did not keep the same large size and alignment.");
            var textBackground = (Button)FindButton(editor, "Tô nền chữ");
            Check(textBackground.Width >= 242 * scale && textBackground.Height >= 41 * scale &&
                textBackground.Left == FindButton(editor, "Màu đang dùng").Parent.Left,
                "The text background button did not align with the large inspector rows.");
            Check(FindButton(editor, "Hoàn tác").Height >= 37 * scale
                && FindButton(editor, "Vừa khung (Ctrl+0)").Width >= 41 * scale,
                "Undo and zoom did not keep their larger click targets.");

            ResizeForLayoutTest(editor, 880, 530);
            Check(rail.VerticalScroll.Visible && inspector.VerticalScroll.Visible &&
                !rail.HorizontalScroll.Visible && !inspector.HorizontalScroll.Visible,
                "Compact editor controls were clipped horizontally or could not scroll.");
            var rotate = FindButton(editor, "Xoay phải 90°");
            inspector.ScrollControlIntoView(rotate);
            var rotateBounds = new Rectangle(inspector.PointToClient(rotate.PointToScreen(Point.Empty)), rotate.Size);
            Check(inspector.ClientRectangle.Contains(rotateBounds), "The last property buttons were unreachable after scrolling.");
        }

        private static void VerifyStrokeField(EditorForm editor, AppSettings settings)
        {
            var field = (DesktopNumberField)typeof(EditorForm).GetField("strokeWidth", PrivateInstance).GetValue(editor);
            var slider = (TrackBar)typeof(EditorForm).GetField("strokeSlider", PrivateInstance).GetValue(editor);
            var up = field.Controls.OfType<DesktopButton>().Single(button => button.Glyph == DesktopIcon.Add);
            var down = field.Controls.OfType<DesktopButton>().Single(button => button.Glyph == DesktopIcon.Dash);
            Check(field.Input.BorderStyle == BorderStyle.None && field.Height >= 37 * editor.DeviceDpi / 96f,
                "The stroke width editor did not use the styled field.");
            up.PerformClick();
            Check(field.Value == 5 && slider.Value == 5 && settings.DrawWidth == 5, "The increase button did not synchronize width.");
            down.PerformClick();
            Check(field.Value == 4 && slider.Value == 4, "The decrease button did not synchronize the slider.");
            field.Input.Text = "27";
            Check(field.Value == 27 && slider.Value == 27 && settings.DrawWidth == 27, "Typing a stroke width did not update all controls.");
            var onKeyDown = typeof(TextBox).GetMethod("OnKeyDown", PrivateInstance);
            field.Input.Text = "99";
            Check(field.Value == 27, "An incomplete stroke width edit changed the live width.");
            onKeyDown.Invoke(field.Input, new object[] { new KeyEventArgs(Keys.Enter) });
            Check(field.Value == 50 && field.Input.Text == "50" && !up.Enabled, "Submitting the width did not clamp to the maximum.");
            field.Input.Text = "";
            onKeyDown.Invoke(field.Input, new object[] { new KeyEventArgs(Keys.Escape) });
            Check(field.Input.Text == "50" && settings.DrawWidth == 50, "Canceling a width edit did not restore the committed number.");
            slider.Value = 4;
            Check(field.Value == 4 && field.Input.Text == "4" && settings.DrawWidth == 4, "Changing the slider did not refresh the width field.");
        }

        private static void ResizeForLayoutTest(EditorForm editor, int logicalWidth, int logicalHeight)
        {
            var target = new Size(logicalWidth * editor.DeviceDpi / 96, logicalHeight * editor.DeviceDpi / 96);
            editor.ClientSize = target;
            Application.DoEvents();
            if (editor.ClientSize != target)
            {
                // WinForms may constrain a top-level test window to the hosted runner's work area.
                Size frame = editor.Size - editor.ClientSize;
                const uint resizeWithoutMovingOrActivating = 0x0002 | 0x0004 | 0x0010 | 0x0400;
                Check(SetWindowPos(editor.Handle, IntPtr.Zero, 0, 0, target.Width + frame.Width,
                    target.Height + frame.Height, resizeWithoutMovingOrActivating), "Could not size the test editor window.");
                Application.DoEvents();
            }
            editor.PerformLayout();
            editor.Controls.Find("Workspace", true).Single().PerformLayout();
            Check(editor.ClientSize.Width == target.Width,
                $"Could not establish a {target.Width}px editor client at DPI {editor.DeviceDpi}. Actual {editor.ClientSize}.");
        }

        private static void VerifyVisualPreviews(string artifactDirectory)
        {
            var settings = new AppSettings { Theme = "light", DrawColor = Color.Firebrick, DrawWidth = 8 };
            using (var editor = new EditorForm(Blank(300, 220), settings)
            {
                WindowState = FormWindowState.Normal, ClientSize = new Size(1240, 680), Opacity = 0, ShowInTaskbar = false
            })
            {
                editor.Show();
                ResizeForLayoutTest(editor, 1240, 680);
                Control canvas = editor.Controls.Find("Canvas", true).Single();
                var document = (EditorDocument)typeof(EditorForm).GetField("document", PrivateInstance).GetValue(editor);

                VerifyColoredSwatch(editor, settings, document);
                VerifyStrokePreviews(editor, canvas, document, settings, artifactDirectory);
                VerifyTextPreviews(editor, canvas, document, settings, artifactDirectory);
            }
        }

        private static void VerifyColoredSwatch(EditorForm editor, AppSettings settings, EditorDocument document)
        {
            Control swatch = editor.Controls.Find("CurrentColor", true).Single();
            Button random = FindButton(editor, "Màu ngẫu nhiên");
            Check(swatch.Parent.Controls.Count == 2 && swatch.Parent == random.Parent && swatch.Width == random.Width &&
                swatch.Top == random.Top && swatch.Right == swatch.Parent.ClientSize.Width,
                "The two color actions did not evenly fill their row.");
            Check(swatch.Visible && swatch.Text.Length == 0 && swatch.BackColor.ToArgb() == Color.Firebrick.ToArgb(),
                "The color inspector did not display the initial color as a swatch without hex text.");
            CheckSwatchPaint(swatch);
            var palette = (List<Button>)typeof(EditorForm).GetField("colorSwatches", PrivateInstance).GetValue(editor);
            Button preset = palette.First(button => ((Color)button.Tag).ToArgb() != Color.Firebrick.ToArgb());
            preset.PerformClick();
            var chosen = (Color)preset.Tag;
            Check(settings.DrawColor.ToArgb() == chosen.ToArgb() && swatch.BackColor.ToArgb() == chosen.ToArgb(),
                "Choosing a preset did not update the visible current color swatch.");
            CheckSwatchPaint(swatch);
            settings.DrawColor = Color.FromArgb(173, 31, 142);
            settings.Save();
            Check(swatch.Text.Length == 0 && swatch.BackColor.ToArgb() == settings.DrawColor.ToArgb(),
                "A custom color did not update the swatch without adding visible text.");
            CheckSwatchPaint(swatch);
            random.PerformClick();
            Check(swatch.BackColor.ToArgb() == settings.DrawColor.ToArgb(), "Selecting a random color left the swatch out of sync.");
            settings.Theme = "dark";
            settings.Save();
            CheckSwatchPaint(swatch);
            settings.Theme = "light";
            settings.Save();
            Check(document.Position == 0 && document.Annotations.Length == 0,
                "Changing the tool color added an annotation or an undo step.");
        }

        private static void CheckSwatchPaint(Control swatch)
        {
            using (var pixels = new Bitmap(swatch.Width, swatch.Height))
            {
                swatch.DrawToBitmap(pixels, new Rectangle(Point.Empty, pixels.Size));
                Check(pixels.GetPixel(pixels.Width / 2, pixels.Height / 2).ToArgb() == swatch.BackColor.ToArgb(),
                    "The visible swatch center does not match the active color.");
            }
        }

        private static void VerifyStrokePreviews(EditorForm editor, Control canvas, EditorDocument document,
            AppSettings settings, string artifactDirectory)
        {
            var anchor = new PointF(124, 91);
            SetCanvasZoom(canvas, 1);
            using (Bitmap export = document.Render())
            {
                foreach (Keys tool in new[] { Keys.D6, Keys.D7, Keys.D8 })
                {
                    Check(TriggerKey(editor, tool), "Could not select a shape preview tool.");
                    LeaveCanvas(canvas);
                    using (Bitmap before = DrawCanvas(canvas))
                    {
                        Point hover = HoverCanvas(canvas, anchor);
                        var expected = new RectangleF(anchor.X - 4, anchor.Y - 4, 8, 8);
                        Check(editor.TryGetToolPreview(anchor, out RectangleF bounds) && bounds == expected,
                            "The shape preview diameter did not match the selected stroke width.");
                        using (Bitmap during = DrawCanvas(canvas))
                        {
                            var aroundPointer = new Rectangle(hover.X - 8, hover.Y - 8, 17, 17);
                            Check(CountPixelDifferences(before, during, aroundPointer) > 12,
                                "The shape stroke ring was absent from the rendered canvas.");
                            Check(during.GetPixel(hover.X, hover.Y).ToArgb() == before.GetPixel(hover.X, hover.Y).ToArgb(),
                                "The stroke preview filled the circle instead of drawing a ring.");
                        }
                        LeaveCanvas(canvas);
                        using (Bitmap after = DrawCanvas(canvas))
                            Check(CountPixelDifferences(before, after, new Rectangle(Point.Empty, before.Size)) == 0,
                                "A shape preview remained after the pointer left.");
                    }
                    Check(document.Position == 0 && document.Annotations.Length == 0,
                        "Hovering with a shape tool changed undo history or annotations.");
                    using (Bitmap afterHover = document.Render())
                        Check(CountPixelDifferences(export, afterHover, new Rectangle(Point.Empty, export.Size)) == 0,
                            "The shape hover preview appeared in the document output.");
                }
            }

            settings.DrawWidth = 18;
            settings.Save();
            SetCanvasZoom(canvas, 2);
            Check(TriggerKey(editor, Keys.D8), "Could not return to the arrow tool.");
            Point pointer = HoverCanvas(canvas, anchor);
            Check(editor.TryGetToolPreview(anchor, out RectangleF wide) && wide.Width == 18 && wide.Height == 18,
                "The stroke preview failed to adopt the new stroke size.");
            using (Bitmap rendered = DrawCanvas(canvas))
                Check(rendered.GetPixel(pointer.X + 18, pointer.Y).ToArgb() != Color.White.ToArgb(),
                    "The stroke preview ring did not scale with the canvas zoom.");
            SavePreviewArtifact(editor, artifactDirectory, "editor-preview-stroke.png");
            Check(TriggerKey(editor, Keys.Control | Keys.D0), "Could not restore fit-to-window.");
        }

        private static void VerifyTextPreviews(EditorForm editor, Control canvas, EditorDocument document,
            AppSettings settings, string artifactDirectory)
        {
            settings.DrawWidth = 5;
            settings.Save();
            var anchor = new PointF(80, 70);
            Check(TriggerKey(editor, Keys.D9), "Could not select the text tool.");
            LeaveCanvas(canvas);
            Point location;
            using (Bitmap before = DrawCanvas(canvas))
            {
                location = HoverCanvas(canvas, anchor);
                Check(editor.TryGetToolPreview(anchor, out RectangleF placeholder) && placeholder.Location == anchor
                    && placeholder.Width > 1 && placeholder.Height > 1, "The text hover frame did not follow the insertion point.");
                Rectangle screenBounds = ToCanvasBounds(canvas, placeholder);
                using (Bitmap onHover = DrawCanvas(canvas))
                    Check(CountPixelDifferences(before, onHover, screenBounds) > 12,
                        "The text hover frame did not appear before entering content.");
            }

            SavePreviewArtifact(editor, artifactDirectory, "editor-preview-text-hover.png");
            Drag(canvas, location, location);
            TextBox input = canvas.Controls.OfType<TextBox>().SingleOrDefault();
            Check(input != null, "Clicking with the text tool did not open the inline editor.");
            Check(editor.TryGetTextCompositionPreview(out RectangleF empty) && empty.Width > 1 && empty.Height > 1,
                "Clicking the canvas lost the text frame before typing.");
            const string shortText = "Ánh";
            const string longText = "Khung văn bản khi đang nhập";
            input.Text = shortText;
            Check(editor.TryGetTextCompositionPreview(out RectangleF shortFrame) && shortFrame.Width > 1
                && shortFrame.Height > 1, "Typing did not update the text preview frame.");
            using (Bitmap shortPaint = DrawCanvas(canvas))
            {
                input.Text = longText;
                Check(editor.TryGetTextCompositionPreview(out RectangleF longFrame) && longFrame.Width > shortFrame.Width
                    && Math.Abs(longFrame.Height - shortFrame.Height) < 1,
                    "The text frame never resized for the actual typed content.");
                Rectangle longBounds = ToCanvasBounds(canvas, longFrame);
                Check(longBounds.Bottom <= input.Top, "The inline text input covers the composing frame.");
                int beyondShortFrame = ToCanvasBounds(canvas, shortFrame).Right + 4;
                int nearImageEdge = ToCanvas(canvas, new PointF(284, 0)).X;
                var extendedEdge = Rectangle.FromLTRB(beyondShortFrame, longBounds.Top,
                    Math.Min(nearImageEdge, longBounds.Right), longBounds.Top + 5);
                using (Bitmap longPaint = DrawCanvas(canvas))
                    Check(CountPixelDifferences(shortPaint, longPaint, extendedEdge) > 12,
                        "The visible text frame did not follow the longer input.");
            }
            SavePreviewArtifact(editor, artifactDirectory, "editor-preview-text-typing.png");

            using (Bitmap export = document.Render())
            using (Bitmap original = Blank(export.Width, export.Height))
                Check(CountPixelDifferences(export, original, new Rectangle(Point.Empty, export.Size)) == 0,
                    "Pending text or its frame appeared in the document output.");
            Check(document.Position == 0 && document.Annotations.Length == 0,
                "Composing text added an annotation or an undo step.");
            Check(TriggerKey(editor, Keys.Enter) && document.Position == 1 && document.Annotations.Single().Text == longText,
                "Enter did not commit the typed text in one undo step.");
            Check(!editor.TryGetTextCompositionPreview(out _), "The text composition frame remained visible after Enter.");

            Check(TriggerKey(editor, Keys.D1), "Could not return to selection mode to edit existing text.");
            var hit = ToCanvas(canvas, new PointF(anchor.X + 4, anchor.Y + 8));
            MethodInfo doubleClick = canvas.GetType().GetMethod("OnMouseDoubleClick", PrivateInstance);
            doubleClick.Invoke(canvas, new object[] { new MouseEventArgs(MouseButtons.Left, 2, hit.X, hit.Y, 0) });
            input = canvas.Controls.OfType<TextBox>().SingleOrDefault();
            Check(input != null && editor.TryGetTextCompositionPreview(out _),
                "Editing existing text did not open the text frame.");
            using (Bitmap committed = document.Render())
            {
                input.Text = shortText;
                using (Bitmap during = document.Render())
                    Check(CountPixelDifferences(committed, during, new Rectangle(Point.Empty, committed.Size)) == 0,
                        "Editing text changed exported pixels before commit.");
            }
            Check(TriggerKey(editor, Keys.Escape) && document.Position == 1 && document.Annotations.Single().Text == longText,
                "Escape did not cancel the pending edit without adding undo history.");
            Check(!editor.TryGetTextCompositionPreview(out _), "The canceled edit left a text composition frame.");
        }

        private static Rectangle ToCanvasBounds(Control canvas, RectangleF imageBounds)
        {
            Point topLeft = ToCanvas(canvas, imageBounds.Location);
            Point bottomRight = ToCanvas(canvas, new PointF(imageBounds.Right, imageBounds.Bottom));
            return Rectangle.FromLTRB(topLeft.X - 1, topLeft.Y - 1, bottomRight.X + 2, bottomRight.Y + 2);
        }

        private static Point HoverCanvas(Control canvas, PointF position)
        {
            Point point = ToCanvas(canvas, position);
            SendMessage(canvas.Handle, 0x0200, IntPtr.Zero, Coordinates(point));
            return point;
        }

        private static void LeaveCanvas(Control canvas)
        {
            typeof(Control).GetMethod("OnMouseLeave", PrivateInstance).Invoke(canvas, new object[] { EventArgs.Empty });
        }

        private static void SavePreviewArtifact(EditorForm editor, string directory, string name)
        {
            if (string.IsNullOrWhiteSpace(directory))
                return;
            Directory.CreateDirectory(directory);
            SaveEditorImage(editor, Path.Combine(directory, name));
        }

        private static Bitmap DrawCanvas(Control canvas)
        {
            var bitmap = new Bitmap(canvas.Width, canvas.Height);
            canvas.DrawToBitmap(bitmap, new Rectangle(Point.Empty, bitmap.Size));
            return bitmap;
        }

        private static int CountPixelDifferences(Bitmap first, Bitmap second, Rectangle bounds)
        {
            int different = 0;
            for (int y = bounds.Top; y < bounds.Bottom; y++)
                for (int x = bounds.Left; x < bounds.Right; x++)
                    if (first.GetPixel(x, y).ToArgb() != second.GetPixel(x, y).ToArgb())
                        different++;
            return different;
        }

        private static void SetCanvasZoom(Control canvas, float zoom)
        {
            MethodInfo setZoom = canvas.GetType().GetMethod("SetZoom", PrivateInstance, null, new[] { typeof(float) }, null);
            setZoom.Invoke(canvas, new object[] { zoom });
        }

        private static void VerifyLargeImagePaint(string artifactDirectory)
        {
            var settings = new AppSettings { Theme = "dark", DrawColor = Color.FromArgb(252, 127, 79), DrawWidth = 7 };
            Bitmap image = Blank(1920, 1080);
            using (Graphics graphics = Graphics.FromImage(image))
            using (var titleFont = new Font("Segoe UI", 50, FontStyle.Bold))
            using (var captionFont = new Font("Segoe UI", 26, FontStyle.Regular))
            using (var header = new SolidBrush(Color.FromArgb(230, 236, 240)))
            using (var panel = new SolidBrush(Color.FromArgb(243, 245, 249)))
            using (var accent = new SolidBrush(Color.FromArgb(48, 100, 122)))
            {
                graphics.FillRectangle(header, 0, 0, 1920, 224);
                graphics.FillRectangle(panel, 95, 310, 790, 655);
                graphics.FillRectangle(panel, 1000, 310, 825, 655);
                graphics.DrawString("Danh sách công việc", titleFont, Brushes.Black, 90, 50);
                graphics.DrawString("Tiến độ trong tuần", captionFont, Brushes.DimGray, 96, 141);
                graphics.DrawString("Cần xử lý", captionFont, Brushes.Black, 130, 354);
                graphics.DrawString("Đang thực hiện", captionFont, Brushes.Black, 1040, 354);
                for (int row = 0; row < 3; row++)
                {
                    int y = 443 + row * 153;
                    graphics.FillRectangle(header, 135, y, 707, 104);
                    graphics.FillRectangle(header, 1040, y, 740, 104);
                    graphics.FillEllipse(accent, 163, y + 28, 49, 49);
                    graphics.FillEllipse(accent, 1068, y + 28, 49, 49);
                    graphics.DrawString(new[] { "Kiểm tra bố cục", "Xác nhận nội dung", "Cập nhật tài liệu" }[row],
                        captionFont, Brushes.Black, 239, y + 29);
                    graphics.DrawString(new[] { "Chuẩn bị bản thử", "Rà soát kết quả", "Tổng hợp phản hồi" }[row],
                        captionFont, Brushes.Black, 1144, y + 29);
                }
            }

            using (var editor = new EditorForm(image, settings)
            {
                WindowState = FormWindowState.Normal, ClientSize = new Size(1320, 755), Opacity = 0, ShowInTaskbar = false
            })
            {
                editor.Show();
                Application.DoEvents();
                Control canvas = editor.Controls.Find("Canvas", true).Single();
                TriggerKey(editor, Keys.D6);
                Drag(canvas, ToCanvas(canvas, new PointF(118, 421)), ToCanvas(canvas, new PointF(860, 567)));
                TriggerKey(editor, Keys.D8);
                Drag(canvas, ToCanvas(canvas, new PointF(1024, 691)), ToCanvas(canvas, new PointF(866, 584)));
                TriggerKey(editor, Keys.D4);

                const int frames = 24;
                Point start = ToCanvas(canvas, new PointF(250, 862));
                SendMessage(canvas.Handle, 0x0201, new IntPtr(1), Coordinates(start));
                using (var frame = new Bitmap(canvas.Width, canvas.Height))
                {
                    var bounds = new Rectangle(Point.Empty, frame.Size);
                    canvas.DrawToBitmap(frame, bounds);
                    var watch = Stopwatch.StartNew();
                    for (int index = 0; index < frames; index++)
                    {
                        Point position = ToCanvas(canvas, new PointF(250 + 14 * index, 864 + index % 3));
                        SendMessage(canvas.Handle, 0x0200, new IntPtr(1), Coordinates(position));
                        canvas.DrawToBitmap(frame, bounds);
                    }
                    watch.Stop();
                    Console.WriteLine("1080p drag and full canvas repaint: {0:F1} ms/frame ({1} frames).",
                        watch.Elapsed.TotalMilliseconds / frames, frames);
                }
                Point end = ToCanvas(canvas, new PointF(600, 864));
                SendMessage(canvas.Handle, 0x0202, IntPtr.Zero, Coordinates(end));
                TriggerKey(editor, Keys.D1);
                if (!string.IsNullOrWhiteSpace(artifactDirectory))
                {
                    Directory.CreateDirectory(artifactDirectory);
                    SaveEditorImage(editor, Path.Combine(artifactDirectory, "editor-smoke-wide.png"));
                    editor.ClientSize = new Size(880, 625);
                    FindButton(editor, "Bảng thuộc tính").PerformClick();
                    Application.DoEvents();
                    SaveEditorImage(editor, Path.Combine(artifactDirectory, "editor-smoke-narrow.png"));
                }
            }
        }

        private static void SaveEditorImage(EditorForm editor, string path)
        {
            using (var rendered = new Bitmap(editor.Width, editor.Height))
            {
                editor.DrawToBitmap(rendered, new Rectangle(Point.Empty, rendered.Size));
                Control inspector = editor.Controls.Find("Inspector", true).Single();
                Control canvas = editor.Controls.Find("Canvas", true).Single();
                if (inspector.Visible && inspector.Bounds.IntersectsWith(canvas.Bounds))
                {
                    Point position = inspector.PointToScreen(Point.Empty);
                    position.Offset(-editor.Left, -editor.Top);
                    inspector.DrawToBitmap(rendered, new Rectangle(position, inspector.Size));
                }
                rendered.Save(path, ImageFormat.Png);
            }
        }

        private static Bitmap Blank(int width, int height)
        {
            var bitmap = new Bitmap(width, height, PixelFormat.Format32bppArgb);
            using (Graphics graphics = Graphics.FromImage(bitmap))
                graphics.Clear(Color.White);
            return bitmap;
        }

        private static Button FindButton(Control root, string accessibleName)
        {
            return root.Controls.Cast<Control>().Select(control =>
            {
                var button = control as Button;
                return button != null && button.AccessibleName == accessibleName ? button : FindButton(control, accessibleName);
            }).FirstOrDefault(button => button != null);
        }

        private static bool TriggerKey(EditorForm editor, Keys key)
        {
            MethodInfo handler = typeof(EditorForm).GetMethod("ProcessCmdKey", PrivateInstance);
            return (bool)handler.Invoke(editor, new object[] { new Message(), key });
        }

        private static Point ToCanvas(Control canvas, PointF pixel)
        {
            MethodInfo convert = canvas.GetType().GetMethod("ToCanvas", PrivateInstance);
            return Point.Round((PointF)convert.Invoke(canvas, new object[] { pixel }));
        }

        [DllImport("user32.dll")]
        private static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetWindowPos(IntPtr window, IntPtr insertAfter,
            int x, int y, int width, int height, uint flags);

        private static void Drag(Control canvas, Point start, Point end)
        {
            SendMessage(canvas.Handle, 0x0201, new IntPtr(1), Coordinates(start));
            if (start != end)
                SendMessage(canvas.Handle, 0x0200, new IntPtr(1), Coordinates(end));
            SendMessage(canvas.Handle, 0x0202, IntPtr.Zero, Coordinates(end));
            Application.DoEvents();
        }

        private static IntPtr Coordinates(Point point)
        {
            return new IntPtr((ushort)point.X | (point.Y << 16));
        }

        private static void Check(bool condition, string message)
        {
            if (!condition)
                throw new InvalidOperationException(message);
        }
    }
}
