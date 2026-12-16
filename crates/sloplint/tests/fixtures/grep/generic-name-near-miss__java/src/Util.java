public record Util(int width) {
    public Util(int width) {
        this.width = Math.max(width, 0);
    }
}
