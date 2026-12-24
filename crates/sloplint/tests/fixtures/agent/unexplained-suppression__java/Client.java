import java.util.List;

class Client {
    <T> List<T> load(Object raw) {
        //noinspection unchecked
        return (List<T>) raw;
    }

    void pause() throws InterruptedException {
        while (!ready()) {
            // noinspection BusyWait
            Thread.sleep(10);
        }
    }

    boolean ready() {
        return true;
    }
}
