using System;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Win32;

namespace ScreenShotToolNative
{
    public sealed class AppSettings
    {
        internal const string ConfigName = "ScreenShotTool_config.json";
        internal const string DefaultCaptureHotkey = "Alt+X";
        internal static readonly string[] EditorActions = { "undo", "redo", "delete", "edit_text" };
        internal static readonly string[] DefaultEditorHotkeys = { "Ctrl+Z", "Ctrl+Y", "Delete", "Double-click" };

        private readonly string configPath;
        private readonly Dictionary<string, string> editorHotkeys = new Dictionary<string, string>();
        private Dictionary<string, object> rawConfig = new Dictionary<string, object>();

        public Color DrawColor { get; set; } = Color.Red;
        public int DrawWidth { get; set; } = 4;
        public string Theme { get; set; } = "system";
        public IDictionary<string, string> EditorHotkeys { get { return editorHotkeys; } }
        public event Action Changed;
        internal event Action<bool> EditingHotkeys;

        internal string CaptureHotkey { get; set; } = DefaultCaptureHotkey;
        internal string DataDirectory { get { return Path.GetDirectoryName(configPath); } }

        public AppSettings()
        {
            string executableDirectory = Path.GetDirectoryName(Application.ExecutablePath);
            string portableConfig = Path.Combine(executableDirectory, ConfigName);
            string appData = Environment.GetEnvironmentVariable("APPDATA");
            configPath = File.Exists(portableConfig) || string.IsNullOrWhiteSpace(appData)
                ? portableConfig
                : Path.Combine(appData, "ScreenShotTool", ConfigName);

            for (int i = 0; i < EditorActions.Length; i++)
                editorHotkeys[EditorActions[i]] = DefaultEditorHotkeys[i];

            foreach (string candidate in new[] { configPath, Path.Combine(Environment.CurrentDirectory, ConfigName) }.Distinct())
            {
                if (!File.Exists(candidate))
                    continue;
                try
                {
                    rawConfig = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(File.ReadAllText(candidate))
                        ?? new Dictionary<string, object>();
                    break;
                }
                catch (Exception error) when (error is IOException || error is UnauthorizedAccessException || error is ArgumentException || error is InvalidOperationException)
                {
                    Log("Không đọc được cấu hình. " + error.Message);
                }
            }

            string loadedColor = Read(rawConfig, "color");
            if (loadedColor.Length == 4 && loadedColor[0] == '#')
                loadedColor = "#" + string.Concat(loadedColor.Skip(1).Select(ch => new string(ch, 2)));
            int rgb;
            if (loadedColor.Length == 7 && loadedColor[0] == '#' && int.TryParse(loadedColor.Substring(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out rgb))
                DrawColor = Color.FromArgb(255, Color.FromArgb(rgb));
            int width;
            if (int.TryParse(Read(rawConfig, "width"), NumberStyles.Integer, CultureInfo.InvariantCulture, out width))
                DrawWidth = Math.Max(1, Math.Min(width, 50));

            string theme = Read(rawConfig, "theme");
            if (theme == "light" || theme == "dark")
                Theme = theme;
            string captureHotkey = Read(rawConfig, "capture_hotkey");
            var capture = Hotkey.Parse(captureHotkey, true);
            if (capture != null)
                CaptureHotkey = capture.Text;

            var savedEditor = rawConfig.ContainsKey("editor_hotkeys") ? rawConfig["editor_hotkeys"] as Dictionary<string, object> : null;
            if (savedEditor == null)
                return;
            foreach (string action in EditorActions)
            {
                string key = Read(savedEditor, action);
                var shortcut = Hotkey.Parse(key, action == "undo" || action == "redo", action == "edit_text");
                if (shortcut != null)
                    editorHotkeys[action] = shortcut.Text;
            }
        }

        private static string Read(IDictionary<string, object> values, string key)
        {
            object value;
            return values.TryGetValue(key, out value) ? Convert.ToString(value, CultureInfo.InvariantCulture) ?? "" : "";
        }

        public void Save()
        {
            rawConfig["color"] = string.Format(CultureInfo.InvariantCulture, "#{0:x2}{1:x2}{2:x2}", DrawColor.R, DrawColor.G, DrawColor.B);
            rawConfig["width"] = Math.Max(1, Math.Min(DrawWidth, 50));
            rawConfig["theme"] = Theme == "auto" ? "system" : Theme;
            rawConfig["capture_hotkey"] = CaptureHotkey;
            var savedEditor = rawConfig.ContainsKey("editor_hotkeys") ? rawConfig["editor_hotkeys"] as Dictionary<string, object> : null;
            savedEditor = savedEditor ?? new Dictionary<string, object>();
            foreach (var shortcut in editorHotkeys)
                savedEditor[shortcut.Key] = shortcut.Value;
            rawConfig["editor_hotkeys"] = savedEditor;

            string temporary = configPath + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                Directory.CreateDirectory(DataDirectory);
                byte[] data = Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(rawConfig));
                using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    stream.Write(data, 0, data.Length);
                    stream.Flush(true);
                }
                if (File.Exists(configPath))
                    File.Replace(temporary, configPath, null);
                else
                    File.Move(temporary, configPath);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                Log("Không lưu được cấu hình. " + error.Message);
            }
            finally
            {
                try { File.Delete(temporary); }
                catch (Exception error) when (error is IOException || error is UnauthorizedAccessException) { }
            }
            Changed?.Invoke();
        }

        public void ShowEditorSettings(IWin32Window owner)
        {
            EditingHotkeys?.Invoke(true);
            try
            {
                using (var dialog = new HotkeyDialog(this))
                    dialog.ShowDialog(owner);
            }
            finally { EditingHotkeys?.Invoke(false); }
        }

        internal bool DarkTheme
        {
            get
            {
                if (Theme == "light" || Theme == "dark")
                    return Theme == "dark";
                try
                {
                    object value = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1);
                    return value is int && (int)value == 0;
                }
                catch (System.Security.SecurityException) { return false; }
            }
        }

        internal void Log(string message)
        {
            try
            {
                Directory.CreateDirectory(DataDirectory);
                string path = Path.Combine(DataDirectory, "ScreenShotTool.log");
                if (File.Exists(path) && new FileInfo(path).Length >= 512 * 1024)
                {
                    File.Delete(path + ".1");
                    File.Move(path, path + ".1");
                }
                File.AppendAllText(path, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture) + "  " + message + Environment.NewLine);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException) { }
        }
    }

    internal sealed class Hotkey
    {
        private static readonly string[] ModifierNames = { "Ctrl", "Alt", "Shift", "Win" };
        private static readonly int[] ModifierMasks = { 2, 1, 4, 8 };
        internal readonly Keys Key;
        internal readonly int Modifiers;
        internal readonly string Text;

        private Hotkey(Keys key, int modifiers, string keyName)
        {
            Key = key;
            Modifiers = modifiers;
            Text = string.Join("+", ModifierNames.Where((name, index) => (modifiers & ModifierMasks[index]) != 0).Concat(new[] { keyName }));
        }

        internal static Hotkey Parse(string value, bool requireModifier, bool allowDoubleClick = false)
        {
            if (string.IsNullOrWhiteSpace(value))
                return null;
            if (allowDoubleClick && string.Equals(value.Trim(), "Double-click", StringComparison.OrdinalIgnoreCase))
                return new Hotkey(Keys.None, 0, "Double-click");

            string[] tokens = value.Replace('-', '+').Split('+').Select(token => token.Trim()).ToArray();
            int modifiers = 0;
            for (int i = 0; i < tokens.Length - 1; i++)
            {
                string token = tokens[i].ToUpperInvariant();
                if (token == "CONTROL" || token == "CONTROL_L" || token == "CONTROL_R")
                    token = "CTRL";
                int index = Array.FindIndex(ModifierNames, name => string.Equals(name, token, StringComparison.OrdinalIgnoreCase));
                if (index < 0 || (modifiers & ModifierMasks[index]) != 0)
                    return null;
                modifiers |= ModifierMasks[index];
            }
            if (requireModifier && modifiers == 0)
                return null;

            string keyName = tokens[tokens.Length - 1].ToUpperInvariant();
            Keys key;
            int function;
            if (keyName.Length == 1 && ((keyName[0] >= 'A' && keyName[0] <= 'Z') || (keyName[0] >= '0' && keyName[0] <= '9')))
                key = (Keys)keyName[0];
            else if (keyName.Length >= 2 && keyName[0] == 'F' && int.TryParse(keyName.Substring(1), out function) && function >= 1 && function <= 12)
                key = Keys.F1 + function - 1;
            else
            {
                switch (keyName)
                {
                    case "DELETE": case "DEL": key = Keys.Delete; break;
                    case "ESC": case "ESCAPE": key = Keys.Escape; break;
                    case "SPACE": key = Keys.Space; break;
                    case "ENTER": case "RETURN": key = Keys.Enter; break;
                    default: return null;
                }
            }
            return FromKey(key, modifiers);
        }

        internal static Hotkey FromKey(Keys key, int modifiers)
        {
            string label;
            if ((key >= Keys.A && key <= Keys.Z) || (key >= Keys.D0 && key <= Keys.D9))
                label = ((char)key).ToString();
            else if (key >= Keys.F1 && key <= Keys.F12)
                label = key.ToString();
            else
            {
                switch (key)
                {
                    case Keys.Delete: label = "Delete"; break;
                    case Keys.Escape: label = "Esc"; break;
                    case Keys.Space: label = "Space"; break;
                    case Keys.Enter: label = "Enter"; break;
                    default: return null;
                }
            }
            return new Hotkey(key, modifiers, label);
        }
    }
}
