public class Converter {
    public UserDto convert(User user) {
        return new UserDto(user.getName(), user.getAge(), user.getEmail(), "none");
    }

    public Insets read(Scanner in) {
        return new Insets(in.nextInt(), in.nextInt(), in.nextInt(), in.nextInt());
    }

    public Insets defaults() {
        return new Insets(Defaults.TOP, Defaults.LEFT, Defaults.BOTTOM, Defaults.RIGHT);
    }
}
