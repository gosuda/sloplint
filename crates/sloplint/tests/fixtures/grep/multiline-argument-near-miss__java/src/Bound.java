public class Bound {
    public int total() {
        int[] data = new int[]{
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            8,
            9,
            10,
            11,
            12,
            13,
            14,
            15
        };
        return add(data);
    }

    public int add(int[] vals) {
        int total = 0;
        for (int v : vals) {
            total += v;
        }
        return total;
    }
}
