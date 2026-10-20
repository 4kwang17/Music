# Presses the keyboard's Play/Pause media key (dev helper, Windows only).
#   powershell -File desktop/ui-dev/media-key.ps1
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class MediaKey {
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
}
"@

$VK_MEDIA_PLAY_PAUSE = 0xB3
$KEYEVENTF_EXTENDEDKEY = 0x1
$KEYEVENTF_KEYUP = 0x2
[MediaKey]::keybd_event($VK_MEDIA_PLAY_PAUSE, 0, $KEYEVENTF_EXTENDEDKEY, [UIntPtr]::Zero)
[MediaKey]::keybd_event($VK_MEDIA_PLAY_PAUSE, 0, $KEYEVENTF_EXTENDEDKEY -bor $KEYEVENTF_KEYUP, [UIntPtr]::Zero)
"pressed Play/Pause"
