using System;
using System.Diagnostics;

class Sync {
    int Total(int[] items) {
        Debugger.Break();
        System.Diagnostics.Debugger.Launch();
        Console.WriteLine("DEBUG: " + items.Length);
        Console.WriteLine($"[DEBUG] {items.Length} items");
        return items.Length;
    }
}
