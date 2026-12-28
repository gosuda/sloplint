package users;

import static org.junit.Assert.assertEquals;

import org.junit.Ignore;
import org.junit.Test;

public class LegacyUsersTest {
    @Test
    @Ignore
    public void removesTheUser() {
        assertEquals(true, Users.remove("a"));
    }

    @Test @org.junit.Ignore public void listsTheUsers() {
        assertEquals(0, Users.list().size());
    }

    @Test(timeout = 1000) @Ignore public void countsTheUsers() {
        assertEquals(0, Users.list().size());
    }
}
