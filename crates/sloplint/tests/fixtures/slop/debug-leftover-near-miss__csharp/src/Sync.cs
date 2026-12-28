using System;
using System.Diagnostics;

class Sync {
    int Total(int[] items) {
        Console.WriteLine("total " + items.Length);
        Console.WriteLine("Debug mode is on");
        Debug.WriteLine("DEBUG: " + items.Length);
        return Debugger.IsAttached ? 0 : items.Length;
    }

    void Debug(string message) {
        Console.WriteLine("[DEBUG] " + message);
    }
}
