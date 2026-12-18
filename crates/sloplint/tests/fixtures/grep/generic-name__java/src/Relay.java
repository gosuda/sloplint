public class Relay {
    public static class Quiet implements Runnable {
        @Override
        public void run() {
            handle();
        }

        public void handle() {
        }
    }
}
