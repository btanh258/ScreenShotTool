using System;
using System.ComponentModel;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

namespace ScreenShotToolNative
{
    internal static class EditorImageFiles
    {
        internal const string OpenFilter =
            "Tất cả ảnh|*.png;*.webp;*.jpg;*.jpeg;*.bmp;*.gif;*.tif;*.tiff;*.ico|Tất cả tệp|*.*";
        internal const string SaveFilter =
            "PNG|*.png|WebP (không mất dữ liệu)|*.webp|JPEG|*.jpg;*.jpeg|BMP|*.bmp";

        internal static Bitmap Load(string path)
        {
            using (var file = File.OpenRead(path))
            {
                var header = new byte[12];
                if (file.Read(header, 0, header.Length) == header.Length &&
                    header[0] == 'R' && header[1] == 'I' && header[2] == 'F' && header[3] == 'F' &&
                    header[8] == 'W' && header[9] == 'E' && header[10] == 'B' && header[11] == 'P')
                {
                    file.Position = 0;
                    using (var source = new MemoryStream())
                    {
                        file.CopyTo(source);
                        return EditorWebP.Load(source.ToArray());
                    }
                }

                file.Position = 0;
                using (Image decoded = Image.FromStream(file, true, true))
                {
                    // Draw into an independent 32-bit surface before closing the stream.
                    var image = new Bitmap(decoded.Width, decoded.Height, PixelFormat.Format32bppArgb);
                    try
                    {
                        using (Graphics graphics = Graphics.FromImage(image))
                        {
                            graphics.CompositingMode = CompositingMode.SourceCopy;
                            var bounds = new Rectangle(0, 0, image.Width, image.Height);
                            graphics.DrawImage(decoded, bounds, bounds, GraphicsUnit.Pixel);
                        }
                        return image;
                    }
                    catch
                    {
                        image.Dispose();
                        throw;
                    }
                }
            }
        }

        internal static void Save(Bitmap image, string path)
        {
            string temporary = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(path)),
                ".ScreenShotTool-" + Guid.NewGuid().ToString("N") + ".tmp");
            try
            {
                switch (Path.GetExtension(path).ToLowerInvariant())
                {
                    case ".webp":
                        EditorWebP.Save(image, temporary);
                        break;
                    case ".jpg":
                    case ".jpeg":
                        using (var flattened = EditorPixels.OnWhite(image))
                        using (var quality = new EncoderParameter(Encoder.Quality, 92L))
                        using (var parameters = new EncoderParameters(1))
                        {
                            parameters.Param[0] = quality;
                            ImageCodecInfo jpeg = ImageCodecInfo.GetImageEncoders()
                                .First(codec => codec.FormatID == ImageFormat.Jpeg.Guid);
                            flattened.Save(temporary, jpeg, parameters);
                        }
                        break;
                    case ".bmp":
                        using (var flattened = EditorPixels.OnWhite(image))
                            flattened.Save(temporary, ImageFormat.Bmp);
                        break;
                    case ".png":
                        image.Save(temporary, ImageFormat.Png);
                        break;
                    default:
                        throw new ArgumentException("Chọn đuôi tệp PNG, WebP, JPEG hoặc BMP.");
                }

                if (File.Exists(path))
                    File.Replace(temporary, path, null);
                else
                    File.Move(temporary, path);
            }
            finally
            {
                try { File.Delete(temporary); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }
    }

    internal static class EditorPixels
    {
        internal static Bitmap Region(Bitmap bitmap, Rectangle bounds)
        {
            var result = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format32bppArgb);
            try
            {
                using (Graphics graphics = Graphics.FromImage(result))
                {
                    graphics.CompositingMode = CompositingMode.SourceCopy;
                    graphics.DrawImage(bitmap, new Rectangle(Point.Empty, bounds.Size), bounds, GraphicsUnit.Pixel);
                }
                return result;
            }
            catch
            {
                result.Dispose();
                throw;
            }
        }

        internal static Bitmap OnWhite(Bitmap bitmap)
        {
            var result = new Bitmap(bitmap.Width, bitmap.Height, PixelFormat.Format24bppRgb);
            using (Graphics graphics = Graphics.FromImage(result))
            {
                graphics.Clear(Color.White);
                graphics.DrawImageUnscaled(bitmap, 0, 0);
            }
            return result;
        }

        internal static Bitmap Transform(Bitmap image, EditorTransform operation)
        {
            var result = (Bitmap)image.Clone();
            switch (operation)
            {
                case EditorTransform.FlipHorizontal: result.RotateFlip(RotateFlipType.RotateNoneFlipX); break;
                case EditorTransform.FlipVertical: result.RotateFlip(RotateFlipType.RotateNoneFlipY); break;
                case EditorTransform.RotateLeft: result.RotateFlip(RotateFlipType.Rotate270FlipNone); break;
                case EditorTransform.RotateRight: result.RotateFlip(RotateFlipType.Rotate90FlipNone); break;
            }
            return result;
        }

        internal static Bitmap Blur(Bitmap source, Rectangle bounds)
        {
            Bitmap result = Region(source, bounds);
            try
            {
                BitmapData bits = result.LockBits(new Rectangle(Point.Empty, result.Size),
                    ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
                try
                {
                    int width = result.Width, height = result.Height, rowBytes = checked(width * 4);
                    var original = new byte[checked(rowBytes * height)];
                    var buffer = new byte[original.Length];
                    for (int y = 0; y < height; y++)
                        Marshal.Copy(IntPtr.Add(bits.Scan0, y * bits.Stride), original, y * rowBytes, rowBytes);

                    // Three equal box passes approximate a Gaussian of radius 15 in linear time.
                    const int radius = 15;
                    for (int pass = 0; pass < 3; pass++)
                    {
                        BlurAxis(original, buffer, height, width, rowBytes, 4, radius);
                        BlurAxis(buffer, original, width, height, 4, rowBytes, radius);
                    }

                    for (int y = 0; y < height; y++)
                        Marshal.Copy(original, y * rowBytes, IntPtr.Add(bits.Scan0, y * bits.Stride), rowBytes);
                }
                finally
                {
                    result.UnlockBits(bits);
                }
                return result;
            }
            catch
            {
                result.Dispose();
                throw;
            }
        }

        private static void BlurAxis(byte[] input, byte[] output, int lines, int length,
            int lineStride, int pixelStride, int radius)
        {
            int samples = radius * 2 + 1;
            int last = length - 1;
            for (int line = 0; line < lines; line++)
            {
                int start = line * lineStride;
                int red = 0, green = 0, blue = 0;
                for (int offset = -radius; offset <= radius; offset++)
                {
                    int sample = start + Math.Max(0, Math.Min(last, offset)) * pixelStride;
                    blue += input[sample];
                    green += input[sample + 1];
                    red += input[sample + 2];
                }
                for (int pixel = 0; pixel < length; pixel++)
                {
                    int target = start + pixel * pixelStride;
                    output[target] = (byte)(blue / samples);
                    output[target + 1] = (byte)(green / samples);
                    output[target + 2] = (byte)(red / samples);
                    output[target + 3] = input[target + 3];
                    int remove = start + Math.Max(0, pixel - radius) * pixelStride;
                    int add = start + Math.Min(last, pixel + radius + 1) * pixelStride;
                    blue += input[add] - input[remove];
                    green += input[add + 1] - input[remove + 1];
                    red += input[add + 2] - input[remove + 2];
                }
            }
        }
    }

    internal sealed class EditorWebP
    {
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate int GetInfo(byte[] bytes, UIntPtr length, out int width, out int height);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate IntPtr DecodeInto(byte[] bytes, UIntPtr length, IntPtr pixels, UIntPtr pixelBytes, int stride);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate UIntPtr Encode(IntPtr pixels, int width, int height, int stride, out IntPtr bytes);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate void Free(IntPtr bytes);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
        [DllImport("kernel32.dll", ExactSpelling = true)]
        private static extern IntPtr GetProcAddress(IntPtr module, string name);

        private static readonly Lazy<EditorWebP> codec = new Lazy<EditorWebP>(() => new EditorWebP());
        private readonly GetInfo getInfo;
        private readonly DecodeInto decode;
        private readonly Encode encode;
        private readonly Free free;

        private EditorWebP()
        {
            const string library = "libwebp.dll";
            using (Stream embedded = Assembly.GetExecutingAssembly()
                .GetManifestResourceStream("ScreenShotToolNative." + library))
            using (var decoded = new MemoryStream())
            {
                if (embedded == null)
                    throw new InvalidOperationException("Bản này thiếu bộ mã hóa WebP.");
                using (var inflater = new DeflateStream(embedded, CompressionMode.Decompress))
                    inflater.CopyTo(decoded);
                decoded.Position = 0;
                byte[] expected;
                using (var hash = SHA256.Create())
                    expected = hash.ComputeHash(decoded);
                string key = BitConverter.ToString(expected).Replace("-", "").ToLowerInvariant();
                string directory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "ScreenShotTool", "codecs", key);
                Directory.CreateDirectory(directory);
                string target = Path.Combine(directory, library);
                if (!HasHash(target, expected))
                {
                    string staged = Path.Combine(directory, Guid.NewGuid().ToString("N") + ".tmp");
                    try
                    {
                        decoded.Position = 0;
                        using (var output = File.Create(staged))
                            decoded.CopyTo(output);
                        if (File.Exists(target))
                            File.Replace(staged, target, null);
                        else
                            File.Move(staged, target);
                    }
                    catch (IOException)
                    {
                        if (!HasHash(target, expected))
                            throw;
                    }
                    finally
                    {
                        File.Delete(staged);
                    }
                }
                const uint SearchDllLoadDir = 0x00000100;
                const uint SearchSystem32 = 0x00000800;
                IntPtr module = LoadLibraryEx(target, IntPtr.Zero, SearchDllLoadDir | SearchSystem32);
                if (module == IntPtr.Zero)
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                getInfo = LoadExport<GetInfo>(module, "WebPGetInfo");
                decode = LoadExport<DecodeInto>(module, "ScreenShotToolDecodeBGRAInto");
                encode = LoadExport<Encode>(module, "WebPEncodeLosslessBGRA");
                free = LoadExport<Free>(module, "WebPFree");
            }
        }

        private static bool HasHash(string path, byte[] expected)
        {
            if (!File.Exists(path))
                return false;
            using (var file = File.OpenRead(path))
            using (var hash = SHA256.Create())
                return hash.ComputeHash(file).SequenceEqual(expected);
        }

        private static T LoadExport<T>(IntPtr module, string name) where T : class
        {
            IntPtr address = GetProcAddress(module, name);
            if (address == IntPtr.Zero)
                throw new EntryPointNotFoundException(name);
            return (T)(object)Marshal.GetDelegateForFunctionPointer(address, typeof(T));
        }

        internal static Bitmap Load(byte[] bytes)
        {
            EditorWebP library = codec.Value;
            var length = new UIntPtr((uint)bytes.Length);
            int width, height;
            if (library.getInfo(bytes, length, out width, out height) == 0)
                throw new InvalidDataException("Không đọc được thông tin ảnh WebP.");
            var image = new Bitmap(width, height, PixelFormat.Format32bppArgb);
            try
            {
                BitmapData bits = image.LockBits(new Rectangle(Point.Empty, image.Size),
                    ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
                try
                {
                    if (library.decode(bytes, length, bits.Scan0, new UIntPtr(checked((uint)(bits.Stride * height))),
                        bits.Stride) == IntPtr.Zero)
                        throw new InvalidDataException("Không giải mã được ảnh WebP.");
                }
                finally
                {
                    image.UnlockBits(bits);
                }
                return image;
            }
            catch
            {
                image.Dispose();
                throw;
            }
        }

        internal static void Save(Bitmap image, string path)
        {
            EditorWebP library = codec.Value;
            IntPtr bytes = IntPtr.Zero;
            try
            {
                BitmapData bits = image.LockBits(new Rectangle(Point.Empty, image.Size),
                    ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
                UIntPtr length;
                try
                {
                    length = library.encode(bits.Scan0, bits.Width, bits.Height, bits.Stride, out bytes);
                }
                finally
                {
                    image.UnlockBits(bits);
                }
                if (length == UIntPtr.Zero || bytes == IntPtr.Zero)
                    throw new IOException("Không mã hóa được ảnh WebP.");
                var output = new byte[checked((int)length.ToUInt64())];
                Marshal.Copy(bytes, output, 0, output.Length);
                File.WriteAllBytes(path, output);
            }
            finally
            {
                if (bytes != IntPtr.Zero)
                    library.free(bytes);
            }
        }
    }
}
