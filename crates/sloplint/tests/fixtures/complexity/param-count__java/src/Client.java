public class Client {
    public String connect(String host, String port, String user, String password, String database, String schema, String timezone, String region) {
        return String.join(" ", host, port, user, password, database, schema, timezone, region);
    }
}

interface Connector {
    String connect(String host, String port, String user, String password, String database, String schema, String timezone, String region);
}
