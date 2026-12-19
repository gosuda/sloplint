public record Lease(int handle) {
    public int handle() {
        return Math.max(handle, 0);
    }
}
