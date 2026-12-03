using System;
using Microsoft.Win32;

namespace ScreenShotToolNative
{
    internal enum StartupState
    {
        Unregistered,
        Enabled,
        DisabledByWindows
    }

    internal sealed class StartupRegistration
    {
        internal const string EntryName = "ScreenShotTool";
        internal const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        internal const string ApprovalKey = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

        private readonly RegistryKey user;
        internal string Command { get; }

        internal StartupRegistration(RegistryKey user, string executablePath)
        {
            this.user = user;
            Command = '"' + executablePath + '"';
        }

        internal StartupState Read()
        {
            using (var run = user.OpenSubKey(RunKey))
                if (!Matches(run))
                    return StartupState.Unregistered;

            // Explorer can disable a Run entry without removing its command.
            using (var approval = user.OpenSubKey(ApprovalKey))
            {
                var status = approval?.GetValue(EntryName) as byte[];
                if (status != null && status.Length >= 4 && (status[0] == 0x03 || status[0] == 0x07)
                    && status[1] == 0 && status[2] == 0 && status[3] == 0)
                    return StartupState.DisabledByWindows;
            }
            return StartupState.Enabled;
        }

        internal StartupState Toggle()
        {
            using (var run = user.CreateSubKey(RunKey))
            {
                if (Matches(run))
                    run.DeleteValue(EntryName, false);
                else
                {
                    if (Command.Length > 260)
                        throw new NotSupportedException("Đường dẫn EXE quá dài cho mục khởi động của Windows.");
                    run.SetValue(EntryName, Command, RegistryValueKind.String);
                }
            }
            return Read();
        }

        private bool Matches(RegistryKey run)
        {
            return string.Equals(run?.GetValue(EntryName, null, RegistryValueOptions.DoNotExpandEnvironmentNames) as string,
                Command, StringComparison.OrdinalIgnoreCase);
        }
    }
}
