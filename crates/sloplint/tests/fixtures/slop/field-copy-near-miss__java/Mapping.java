class Mapping {
    static class Row {
        int x, y, width, height;
    }
    record Rect(int x, int y, int width, int height) {}
    record Normalized(int x, int y, int width, int height) {
        Normalized { width = Math.abs(width); }
    }
    record Scaled(long x, long y, long width, long height) {
        Scaled(int x, int y, int width, int height) {
            this(x, y, 2L * width, 2L * height);
        }
    }
    record Computed(int x, int y, int width, int height) {
        public int height() { return Math.abs(height); }
    }
    static class Box {
        Box(int left, int top, int right, int bottom) {}
    }

    Box ordinaryClass(Row row) {
        return new Box(row.x, row.y, row.width, row.height);
    }

    Normalized compact(Row row) {
        return new Normalized(row.x, row.y, row.width, row.height);
    }

    Scaled overloaded(Row row) {
        return new Scaled(row.x, row.y, row.width, row.height);
    }

    Rect customAccessor(Computed row) {
        return new Rect(row.x(), row.y(), row.width(), row.height());
    }

    Rect duplicate(Row row) {
        return new Rect(row.x, row.y, row.width, row.width);
    }
}
