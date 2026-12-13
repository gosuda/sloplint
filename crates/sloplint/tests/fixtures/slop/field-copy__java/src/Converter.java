public class Converter {
    public UserDto convert(User user) {
        return new UserDto(user.getName(), user.getAge(), user.getEmail(), user.getPhone());
    }
}
