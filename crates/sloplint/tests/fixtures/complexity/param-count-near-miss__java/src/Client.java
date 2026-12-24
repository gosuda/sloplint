public class Client {
    public String connect(String host, String port, String user, String password, String database, String schema, String timezone) {
        return String.join(" ", host, port, user, password, database, schema, timezone);
    }
}

record Endpoint(String host, String port, String user, String password, String database, String schema, String timezone, String region) {}

class Remote implements Connector {
    @Override
    public String connect(String host, String port, String user, String password, String database, String schema, String timezone, String region) {
        return host;
    }
}
