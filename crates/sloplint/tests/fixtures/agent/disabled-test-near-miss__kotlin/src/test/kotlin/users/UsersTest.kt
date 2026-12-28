package users

import kotlin.test.assertEquals
import org.junit.jupiter.api.Disabled
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.condition.DisabledOnOs
import org.junit.jupiter.api.condition.OS

class UsersTest {
    @Test
    @Disabled("needs a database")
    fun `returns nothing for a missing user`() {
        assertEquals(null, find(""))
    }

    @Test
    @Disabled // flaky on CI
    fun trimsTheId() {
        assertEquals("a", find(" a "))
    }

    @Test
    @DisabledOnOs(OS.WINDOWS)
    fun readsTheHomeDirectory() {
        assertEquals("a", find("a"))
    }
}
