package shop.stock

object Prices {
  val rate: Int = 2
  given Ordering[Int] = Ordering.Int
}
