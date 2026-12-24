using System;
using System.Collections.Generic;

public class Cache
{
    private readonly Dictionary<string, string> entries = new();

    public string Load(string key)
    {
        return entries[key];
    }

    public void Remove(string key)
    {
        throw new NotSupportedException();
    }

    public static Exception NotImplemented(string what)
    {
        return new InvalidOperationException(what + " is not implemented");
    }
}
