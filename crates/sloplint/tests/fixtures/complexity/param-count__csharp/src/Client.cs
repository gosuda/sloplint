public class Client
{
    public string Connect(string host, string port, string user, string password, string database, string schema, string timezone, string region)
    {
        return string.Join(" ", host, port, user, password, database, schema, timezone, region);
    }
}
