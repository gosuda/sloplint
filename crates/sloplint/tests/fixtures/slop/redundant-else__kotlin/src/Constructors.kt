class Constructors(stop: Boolean) {
    constructor(stop: Boolean, marker: Int) : this(stop) {
        if (stop) {
            return
        } else {
            consume(marker)
        }
    }

    constructor(value: Any) : this(true) {
        if (value == null) {
            throw IllegalArgumentException()
        } else {
            consume(value)
        }
    }

    private fun consume(value: Any) {}
}
