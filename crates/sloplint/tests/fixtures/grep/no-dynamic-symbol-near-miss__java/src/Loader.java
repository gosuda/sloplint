public class Loader {
    public Class<?> load() throws ClassNotFoundException {
        return Class.forName("com.example.Plugin");
    }
}

final class Registry {
    static final class Class {
        static String forName(String key) { return key.trim(); }
    }

    String lookup(String key) { return Class.forName(key); }
}
