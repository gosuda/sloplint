import java.util.HashMap;
import java.util.Map;

public class Cache {
    private final Map<String, String> entries = new HashMap<>();

    public String load(String key) {
        return entries.get(key);
    }

    public void remove(String key) {
        throw new UnsupportedOperationException();
    }

    static IllegalStateException notImplemented(String what) {
        return new IllegalStateException(what + " is not implemented");
    }

    public void clear() {
        entries.clear();
        throw new IllegalStateException("clear is not implemented for shared caches");
    }
}

interface Source {
    default String name() {
        throw new UnsupportedOperationException("not implemented");
    }
}
