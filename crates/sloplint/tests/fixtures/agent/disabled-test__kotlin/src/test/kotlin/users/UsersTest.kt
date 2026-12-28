package users

import kotlin.test.assertEquals
import org.junit.jupiter.api.Disabled
import org.junit.jupiter.api.Test

class UsersTest {
    @Test
    @Disabled
    fun `returns nothing for a missing user`() {
        assertEquals(null, find(""))
    }

    @Disabled
    @Test
    fun trimsTheId() {
        assertEquals("a", find(" a "))
    }
}
