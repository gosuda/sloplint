public class Client
{
    public string Connect(string host, string port, string user, string password, string database, string schema, string timezone)
    {
        return string.Join(" ", host, port, user, password, database, schema, timezone);
    }
}

public class Remote : Connector
{
    public override string Connect(string host, string port, string user, string password, string database, string schema, string timezone, string region)
    {
        return host;
    }
}
