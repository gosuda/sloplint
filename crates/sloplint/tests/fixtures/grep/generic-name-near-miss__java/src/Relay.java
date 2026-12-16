public class Relay {
    public static final Runnable QUIET = new Runnable() {
        @Override
        public void run() {
            handle();
        }

        public void handle() {
        }
    };
}
