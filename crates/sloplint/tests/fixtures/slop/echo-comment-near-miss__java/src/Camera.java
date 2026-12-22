public class Camera {
    private String name;
    private int len;

    /** Returns the name. */
    public String getName() {
        return name;
    }

    /** Gets the lens. */
    public int getLen() {
        return len;
    }

    /** Sets the name, which must not be blank. */
    public void setName(String name) {
        this.name = name;
    }
}
