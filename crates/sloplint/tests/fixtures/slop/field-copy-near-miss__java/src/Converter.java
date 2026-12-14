public class Converter {
    public UserDto convert(User user) {
        return new UserDto(user.getName(), user.getAge(), user.getEmail(), "none");
    }

    public Insets read(Scanner in) {
        return new Insets(in.nextInt(/* top */), in.nextInt(/* left */), in.nextInt(/* bottom */), in.nextInt(/* right */));
    }

    public Insets defaults() {
        return new Insets(Defaults.TOP, Defaults.LEFT, Defaults.BOTTOM, Defaults.RIGHT);
    }
}
