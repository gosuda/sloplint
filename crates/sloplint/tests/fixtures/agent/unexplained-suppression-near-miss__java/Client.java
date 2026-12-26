import java.util.List;

class Client {
    <T> List<T> load(Object raw) {
        // The caller checks the element type before it stores the list.
        //noinspection unchecked
        return (List<T>) raw;
    }

    void pause() throws InterruptedException {
        while (!ready()) {
            // noinspection BusyWait -- the probe has no callback to wait on
            Thread.sleep(10);
        }
    }

    boolean ready() {
        return true;
    }
}
