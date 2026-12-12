param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$Icon
)

$ErrorActionPreference = 'Stop'

if (-not ('LaS.LauncherIcon' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

namespace LaS {
    public static class LauncherIcon {
        private const int IconResource = 3;
        private const int IconGroupResource = 14;
        // The pinned Electron launcher uses group 1 with language en-US.
        private const int LauncherGroup = 1;
        private const ushort LauncherLanguage = 1033;

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr BeginUpdateResource(string path, bool deleteExisting);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool UpdateResource(IntPtr handle, IntPtr type, IntPtr name,
            ushort language, byte[] data, int size);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool EndUpdateResource(IntPtr handle, bool discard);

        public static void Replace(string executable, string iconPath) {
            byte[] icon = File.ReadAllBytes(iconPath);
            if (icon.Length < 6 || BitConverter.ToUInt16(icon, 0) != 0 || BitConverter.ToUInt16(icon, 2) != 1)
                throw new InvalidDataException("Expected a Windows icon file.");
            int count = BitConverter.ToUInt16(icon, 4);
            int directoryEnd = 6 + 16 * count;
            if (count == 0 || directoryEnd > icon.Length)
                throw new InvalidDataException("Invalid icon directory.");

            byte[] group = new byte[6 + 14 * count];
            Buffer.BlockCopy(icon, 0, group, 0, 6);
            IntPtr handle = BeginUpdateResource(executable, false);
            if (handle == IntPtr.Zero) throw new Win32Exception();

            bool complete = false;
            try {
                for (int index = 0; index < count; index++) {
                    int entry = 6 + 16 * index;
                    int groupEntry = 6 + 14 * index;
                    int size = BitConverter.ToInt32(icon, entry + 8);
                    int offset = BitConverter.ToInt32(icon, entry + 12);
                    if (offset < directoryEnd || size <= 0 || offset > icon.Length - size)
                        throw new InvalidDataException("Invalid icon image.");

                    // The EXE group stores a resource ID in place of each ICO file offset.
                    ushort id = (ushort)(index + 1);
                    Buffer.BlockCopy(icon, entry, group, groupEntry, 12);
                    Buffer.BlockCopy(BitConverter.GetBytes(id), 0, group, groupEntry + 12, 2);
                    byte[] image = new byte[size];
                    Buffer.BlockCopy(icon, offset, image, 0, size);
                    Write(handle, IconResource, id, image);
                }
                Write(handle, IconGroupResource, LauncherGroup, group);
                complete = true;
            } finally {
                if (!EndUpdateResource(handle, !complete) && complete) throw new Win32Exception();
            }
        }

        private static void Write(IntPtr handle, int type, int name, byte[] data) {
            if (!UpdateResource(handle, (IntPtr)type, (IntPtr)name, LauncherLanguage, data, data.Length))
                throw new Win32Exception();
        }
    }
}
'@
}

[LaS.LauncherIcon]::Replace($Executable, $Icon)
