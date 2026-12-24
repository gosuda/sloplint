public class Camera {
    private String name;
    private int len;

    /** Gets the lens. */
    public int getLen() {
        return len;
    }

    /** Sets the name, which must not be blank. */
    public void setName(String name) {
        this.name = name;
    }

    /** Returns the name, or null before the first sync. */
    public String getName() {
        return name;
    }

    /** Returns the zoom. */
    public int resetZoom() {
        return 0;
    }
}
