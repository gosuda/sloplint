typedef enum {
    ShapeCircle,
    ShapeSquare
} Shape;

int Corners(Shape shape) {
    switch (shape) {
        case ShapeCircle:
            return 0;
        case ShapeSquare:
            return 4;
        default:
            return -1;
    }
}
