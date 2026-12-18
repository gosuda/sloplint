record User(String name, int age, String email, String phone) {}

record UserDto(String name, int age, String email, String phone) {
    static UserDto from(User user) {
        return new UserDto(user.name(), user.age(), user.email(), user.phone());
    }
}

class Convert {
    static class Row {
        String street, city, state, zip;
    }

    static Address address(Row row) {
        return new Address(row.street, row.city, /* region */ row.state, row.zip);
    }

    record Address(String street, String city, String state, String zip) {}
}
