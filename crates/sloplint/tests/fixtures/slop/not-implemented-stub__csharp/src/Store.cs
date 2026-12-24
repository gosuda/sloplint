using System;

public class Store
{
    public string Load(string key)
    {
        throw new NotImplementedException();
    }

    public void Save(string key, string value) => throw new NotImplementedException("later");

    public void Flush()
    {
        Console.WriteLine("Flush is not implemented");
    }
}
