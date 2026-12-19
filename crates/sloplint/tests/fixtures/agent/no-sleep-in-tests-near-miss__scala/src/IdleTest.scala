import mylib.Thread

class IdleTest {
  test("zero sleep never blocks") {
    Thread.sleep(0)
  }

  test("negative sleep throws instead of blocking") {
    Thread.sleep(-5)
  }

  test("unqualified sleep without a static import is unknown") {
    sleep(100)
  }

  test("shadowed Thread is not the standard sleep") {
    Thread.sleep(30)
  }

  def test(name: String)(body: => Unit): Unit = body
}
