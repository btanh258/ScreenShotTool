using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

namespace ScreenShotToolNative
{
    internal sealed class CaptureSmartTargets
    {
        private const int EdgeContrast = 24;
        private const int SideContrast = 17;
        private const int MinimumTarget = 41;
        private const int EdgeBucketWidth = 4;
        private const int MaxEdgesPerBucket = 24;
        private const int MaxTargets = 600;

        private readonly byte[] pixels;
        private readonly int width;
        private readonly int height;
        private readonly int step;

        private CaptureSmartTargets(int width, int height, int step)
        {
            this.width = width;
            this.height = height;
            this.step = step;
            pixels = new byte[width * height];
        }

        internal static CaptureSmartTargets Sample(Bitmap screenshot)
        {
            int step = Math.Max(2, (Math.Max(screenshot.Width, screenshot.Height) + 2047) / 2048);
            var image = new CaptureSmartTargets(screenshot.Width / step, screenshot.Height / step, step);
            var data = screenshot.LockBits(new Rectangle(Point.Empty, screenshot.Size), ImageLockMode.ReadOnly,
                PixelFormat.Format32bppRgb);
            try
            {
                var line = new int[screenshot.Width];
                int offset = 0;
                for (int y = 0; y < image.height; y++)
                {
                    Marshal.Copy(IntPtr.Add(data.Scan0, y * step * data.Stride), line, 0, line.Length);
                    for (int x = 0; x < image.width; x++)
                    {
                        int colour = line[x * step];
                        image.pixels[offset++] = (byte)(((colour & 255) * 29 + ((colour >> 8) & 255) * 150 +
                            ((colour >> 16) & 255) * 77) >> 8);
                    }
                }
            }
            finally
            {
                screenshot.UnlockBits(data);
            }
            return image;
        }

        internal List<Rectangle> Find()
        {
            // Matching horizontal edges proposes boxes. Checking both sides removes isolated separators and text.
            var targets = new List<Rectangle>();
            var seen = new HashSet<Rectangle>();
            var edges = new Dictionary<long, List<Edge>>();
            int minimumSpan = (MinimumTarget + step - 1) / step;
            for (int y = 1; y < height && targets.Count < MaxTargets; y++)
            {
                int x = 0;
                while (x < width && targets.Count < MaxTargets)
                {
                    if (!HasHorizontalContrast(x, y))
                    {
                        x++;
                        continue;
                    }

                    int left = x;
                    int right = x + 1;
                    for (x++; x < width && x - right <= 2; x++)
                    {
                        if (HasHorizontalContrast(x, y))
                            right = x + 1;
                    }

                    if (right - left < minimumSpan || (right - left) * step > width * step - 20)
                        continue;

                    var bottom = new Edge(left, right, y);
                    var match = FindTopEdge(edges, bottom, minimumSpan);
                    if (match.HasValue)
                    {
                        var top = match.Value;
                        var rectangle = Rectangle.FromLTRB(Math.Min(left, top.Left) * step, top.Y * step,
                            Math.Max(right, top.Right) * step, y * step);
                        if (seen.Add(rectangle))
                            targets.Add(rectangle);
                    }

                    RememberEdge(edges, bottom);
                }
            }
            return targets;
        }

        private Edge? FindTopEdge(Dictionary<long, List<Edge>> edges, Edge bottom, int minimumSpan)
        {
            int bucketLeft = bottom.Left / EdgeBucketWidth;
            int bucketRight = bottom.Right / EdgeBucketWidth;
            Edge? nearest = null;
            for (int left = bucketLeft - 1; left <= bucketLeft + 1; left++)
            {
                for (int right = bucketRight - 1; right <= bucketRight + 1; right++)
                {
                    List<Edge> possible;
                    if (!edges.TryGetValue(BucketKey(left, right), out possible))
                        continue;
                    for (int i = possible.Count - 1; i >= 0; i--)
                    {
                        var top = possible[i];
                        int boxHeight = bottom.Y - top.Y;
                        if (boxHeight < minimumSpan)
                            continue;
                        if ((nearest.HasValue && top.Y <= nearest.Value.Y) || boxHeight * step > height * step - 20)
                            break;
                        if (Math.Abs(top.Left - bottom.Left) <= 3 && Math.Abs(top.Right - bottom.Right) <= 3 &&
                            HasVerticalSides(top, bottom))
                        {
                            nearest = top;
                            break;
                        }
                    }
                }
            }
            return nearest;
        }

        private static void RememberEdge(Dictionary<long, List<Edge>> edges, Edge edge)
        {
            long key = BucketKey(edge.Left / EdgeBucketWidth, edge.Right / EdgeBucketWidth);
            List<Edge> candidates;
            if (!edges.TryGetValue(key, out candidates))
            {
                candidates = new List<Edge>();
                edges.Add(key, candidates);
            }
            if (candidates.Count == MaxEdgesPerBucket)
                candidates.RemoveAt(0);
            candidates.Add(edge);
        }

        private bool HasHorizontalContrast(int x, int y)
        {
            return Math.Abs(pixels[y * width + x] - pixels[(y - 1) * width + x]) >= EdgeContrast;
        }

        private bool HasVerticalSides(Edge top, Edge bottom)
        {
            const int samples = 9;
            const int minimumMatches = 7;
            int leftMatches = 0;
            int rightMatches = 0;
            int height = bottom.Y - top.Y;
            for (int i = 1; i <= samples; i++)
            {
                int y = top.Y + height * i / (samples + 1);
                if (HasVerticalContrast(y, (top.Left + bottom.Left) / 2))
                    leftMatches++;
                if (HasVerticalContrast(y, (top.Right + bottom.Right) / 2))
                    rightMatches++;
            }
            return leftMatches >= minimumMatches && rightMatches >= minimumMatches;
        }

        private bool HasVerticalContrast(int y, int expectedX)
        {
            int row = y * width;
            for (int x = Math.Max(1, expectedX - 3); x <= Math.Min(width - 1, expectedX + 3); x++)
            {
                if (Math.Abs(pixels[row + x] - pixels[row + x - 1]) >= SideContrast)
                    return true;
            }
            return false;
        }

        private static long BucketKey(int left, int right)
        {
            return ((long)left << 32) | (uint)right;
        }

        private struct Edge
        {
            internal readonly int Left;
            internal readonly int Right;
            internal readonly int Y;

            internal Edge(int left, int right, int y)
            {
                Left = left;
                Right = right;
                Y = y;
            }
        }
    }
}
