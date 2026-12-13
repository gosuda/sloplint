public class Converter {
    public UserDto convert(User user) {
        return new UserDto(user.getName(), user.getAge(), user.getEmail(), "none");
    }

    public Insets defaults() {
        return new Insets(Defaults.TOP, Defaults.LEFT, Defaults.BOTTOM, Defaults.RIGHT);
    }
}
