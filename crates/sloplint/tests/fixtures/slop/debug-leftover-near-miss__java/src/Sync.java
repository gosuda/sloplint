package sync;

import java.io.PrintWriter;

class Sync {
    int total(int[] items, PrintWriter out) {
        try {
            return items.length;
        } catch (RuntimeException e) {
            e.printStackTrace(out);
            System.out.println("total failed");
            System.out.println("Debug mode is on");
            return 0;
        }
    }

    void debug(String message) {
        System.out.println("[DEBUG] " + message);
    }

    public static void main(String[] args) {
        try {
            new Sync().total(new int[0], new PrintWriter(System.out));
        } catch (RuntimeException e) {
            e.printStackTrace();
        }
    }
}
