class Shelter {
    public static class Codec {
        public void handle(String frame) {
        }
    }

    public interface Port {
        void handle(String frame);
    }

    public record Entry(int key) {
        public Entry {
        }

        public int process() {
            return key;
        }
    }
}
