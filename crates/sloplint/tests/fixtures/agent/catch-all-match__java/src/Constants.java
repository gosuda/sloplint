public class Constants {
    public String qualified(Signal signal) {
        return switch (signal) {
            case Color.RED -> "red";
            case Color.GREEN -> "green";
            default -> "other";
        };
    }

    public String groups(Color color) {
        switch (color) {
            case RED:
            case GREEN:
                return "warm";
            default:
                return "other";
        }
    }

    public String constantsBesideType(Signal signal) {
        return switch (signal) {
            case Color.RED -> "red";
            case Color.GREEN -> "green";
            case Sound sound -> sound.name();
            default -> "other";
        };
    }
}
