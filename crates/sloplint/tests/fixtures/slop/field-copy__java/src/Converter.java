public class Converter {
    public UserDto convert(User user) {
        return new UserDto(user.getName(), user.getAge(), user.getEmail(), user.getPhone());
    }

    public UserDto annotated(User user) {
        return new UserDto(
            user.getName(), // shown
            user.getAge(/* years */),
            user.getEmail(),
            user.getPhone());
    }
}
