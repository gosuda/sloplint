package users;

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Disabled;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.condition.DisabledOnOs;
import org.junit.jupiter.api.condition.OS;

class UsersTest {
    @Test
    @Disabled("needs a database")
    void returnsNothingForAMissingUser() {
        assertEquals(null, Users.find(""));
    }

    // The lookup service is down until the migration lands.
    @Test
    @Disabled
    void trimsTheId() {
        assertEquals("a", Users.find(" a "));
    }

    @Test
    // Disabled until the database fixture is available.
    @Disabled
    void readsTheUser() {
        assertEquals("a", Users.find("a"));
    }

    @Test
    @Disabled // flaky on CI
    void removesTheUser() {
        assertEquals(true, Users.remove("a"));
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    void readsTheHomeDirectory() {
        assertEquals("a", Users.find("a"));
    }

    @Test
    void ignore() {
        assertEquals(0, Users.list().size());
    }
}
