import java.util.concurrent.Callable;

public interface TaskSource {
    Callable<String> TASK = new Callable<String>() {
        public String call() throws Exception {
            return "task";
        }
    };

    public String load() throws Exception;
}
