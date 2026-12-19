public record Lease(int handle) {
    public int handle(int offset) {
        return handle + offset;
    }
}
