package users

import io.kotest.core.spec.style.DescribeSpec
import io.kotest.matchers.shouldBe

class UsersSpec : DescribeSpec({
    describe("find") {
        // The lookup service is down until the migration lands.
        xit("returns nothing for a missing user") {
            find("") shouldBe null
        }

        xit("skipped, the lookup service is not deployed") { }
    }
})
