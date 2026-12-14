import java.lang.Exception;
import java.util.concurrent.Callable;

public class QueuedLoader {
    private final Callable<String> task = new Callable<String>() {
        public String call() throws Exception {
            return new Loader().load("queue");
        }
    };

    public String load() throws Exception {
        return task.call();
    }
}
