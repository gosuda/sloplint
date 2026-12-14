import java.io.IOException;
import java.util.concurrent.Callable;

public class Loader {
    private final Callable<String> readHeader = new Callable<String>() {
        @Override
        public String call() throws Exception {
            return load("header");
        }
    };

    public String load(String path) throws IOException {
        return path;
    }

    public <Exception extends IOException> void report(Exception failure) throws Exception {
        throw failure;
    }

    public static class PendingLoad<Exception extends IOException> {
        public void cancel(Exception reason) throws Exception {
            throw reason;
        }
    }

    public static class Archive {
        public void verify(String manifest) throws Exception {
            if (manifest.isBlank()) {
                throw new Exception();
            }
        }

        public static class Exception extends IOException {}
    }
}
