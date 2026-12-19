data class Record(
    // 1. issuer
    val issuer: String,
    // 2. billing month
    val month: Int,
)

val price = {
    // 1. base
    base: Int,
    // 2. rate
    rate: Int -> base * rate
}
