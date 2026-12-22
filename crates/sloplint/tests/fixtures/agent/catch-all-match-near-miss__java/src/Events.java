public class Events {
    public int types(Object event) {
        return switch (event) {
            case Long id -> 1;
            case String name when name.isEmpty() -> 2;
            case String name -> 3;
            default -> 0;
        };
    }

    public int records(Object event) {
        return switch (event) {
            case Created(String id) -> 1;
            case Moved(String from, String to) -> 2;
            default -> 0;
        };
    }

    public int groups(Object event) {
        switch (event) {
            case Long id:
                return 1;
            case String name:
                return 2;
            default:
                return 0;
        }
    }

    public int oneConstantBesideTypes(Object event) {
        return switch (event) {
            case Color.RED -> 1;
            case Long id -> 2;
            case String name -> 3;
            default -> 0;
        };
    }
}
