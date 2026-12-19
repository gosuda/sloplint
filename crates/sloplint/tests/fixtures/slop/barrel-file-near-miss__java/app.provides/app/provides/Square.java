package app.provides;

import app.core.Shape;

public final class Square implements Shape {
    @Override
    public int corners() {
        return 4;
    }
}
