package users

import io.kotest.core.spec.style.DescribeSpec
import io.kotest.matchers.shouldBe

class UsersSpec : DescribeSpec({
    describe("find") {
        it("returns the user") {
            find("a") shouldBe "a"
        }

        xit("returns nothing for a missing user") {
            find("") shouldBe null
        }
    }

    xdescribe("remove") {
        it("removes the user") {
            remove("a") shouldBe true
        }
    }
})
