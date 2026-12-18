public record Handle(long descriptor) {
    public Handle {
        if (descriptor < 0) {
            throw new IllegalArgumentException("negative descriptor");
        }
    }

    public long process() {
        return descriptor;
    }
}
