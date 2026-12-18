interface Gate {
    void handle(String frame);

    default void process() {
    }
}
