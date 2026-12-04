using System;
using System.Runtime.InteropServices;
using System.Threading;

public class PageWindow
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Rectangle
    {
        public int Left, Top, Right, Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct Point
    {
        public int X, Y;
    }

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr window, out Rectangle rectangle);

    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    public static extern void mouse_event(uint action, uint x, uint y, uint data, UIntPtr extra);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr window);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    public static extern IntPtr WindowFromPoint(Point point);

    [DllImport("user32.dll")]
    public static extern IntPtr GetAncestor(IntPtr window, uint which);

    const uint LeftButtonDown = 2;
    const uint LeftButtonUp = 4;
    const uint RootWindow = 2;

    public static bool Click(int processId)
    {
        for (int look = 0; look < 100; look++)
        {
            IntPtr window = System.Diagnostics.Process.GetProcessById(processId).MainWindowHandle;
            Rectangle rectangle;
            if (window != IntPtr.Zero && GetWindowRect(window, out rectangle))
            {
                Point middle;
                middle.X = (rectangle.Left + rectangle.Right) / 2;
                middle.Y = (rectangle.Top + rectangle.Bottom) / 2;
                if (GetForegroundWindow() == window && GetAncestor(WindowFromPoint(middle), RootWindow) == window)
                {
                    Thread.Sleep(300);
                    SetCursorPos(middle.X, middle.Y);
                    mouse_event(LeftButtonDown, 0, 0, 0, UIntPtr.Zero);
                    mouse_event(LeftButtonUp, 0, 0, 0, UIntPtr.Zero);
                    return true;
                }
                SetForegroundWindow(window);
            }
            Thread.Sleep(100);
        }
        return false;
    }
}
