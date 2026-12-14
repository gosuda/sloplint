import java.util.concurrent.Callable;

public enum TaskMode implements Callable<String> {
    QUEUED {
        public String call() throws Exception {
            return "queued";
        }
    };

    public String run() throws Exception {
        return QUEUED.call();
    }
}
