record User(String name, int age, String email, String phone) {}
record UserDto(String name, int age, String email, String phone) {}
record Contact(String name, int age, String phone, String email) {}
record Brief(String name, int age, String email) {}

class Convert {
    UserDto swapped(User user) {
        return new UserDto(user.phone(), user.age(), user.email(), user.name());
    }

    Contact differentOrder(User user) {
        return new Contact(user.name(), user.age(), user.email(), user.phone());
    }

    UserDto mixed(User user, User other) {
        return new UserDto(user.name(), user.age(), user.email(), other.phone());
    }

    UserDto birthday(User user) {
        return new UserDto(user.name(), user.age() + 1, user.email(), user.phone());
    }

    User rebuild(User user) {
        return new User(user.name(), user.age(), user.email(), user.phone());
    }

    Brief shorter(User user) {
        return new Brief(user.name(), user.age(), user.email());
    }

    UserDto ordinaryMethod(User user) {
        return UserDto(user.name(), user.age(), user.email(), user.phone());
    }

    UserDto UserDto(String name, int age, String email, String phone) {
        return new UserDto(name, age, email, phone);
    }
}
