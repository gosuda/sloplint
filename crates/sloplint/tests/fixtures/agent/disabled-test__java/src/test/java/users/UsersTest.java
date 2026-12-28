package users;

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Disabled;
import org.junit.jupiter.api.Test;

class UsersTest {
    @Test
    @Disabled
    void returnsNothingForAMissingUser() {
        assertEquals(null, Users.find(""));
    }

    @Disabled
    @Test
    void trimsTheId() {
        assertEquals("a", Users.find(" a "));
    }

    @Test
    @Disabled()
    void removesTheUser() {
        assertEquals(true, Users.remove("a"));
    }

    @Test
    @Disabled("")
    void countsTheUsers() {
        assertEquals(0, Users.list().size());
    }
}
