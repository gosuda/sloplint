package sync;

class Sync {
    int total(int[] items) {
        try {
            return items.length;
        } catch (RuntimeException e) {
            e.printStackTrace();
            System.out.println("DEBUG: " + items.length);
            return 0;
        }
    }

    void close(AutoCloseable resource) {
        try {
            resource.close();
        } catch (Exception e) {
            e.getCause().printStackTrace();
            System.err.println("[DEBUG_LOG] close failed");
        }
    }
}
