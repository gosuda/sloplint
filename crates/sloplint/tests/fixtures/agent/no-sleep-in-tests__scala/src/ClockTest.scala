import org.scalatest.funsuite.AnyFunSuite

class ClockTest extends AnyFunSuite {
  test("worker appears") {
    Thread.sleep(50)
  }

  test("qualified sleep blocks") {
    java.lang.Thread.sleep(100)
  }

  test("steady state needs no sleep") {
    assert(1 + 1 == 2)
  }
}
