class Checks {
    fun value(stop: Boolean): Int {
        val result = if (stop) {
            return 0
        } else {
            1
        }
        return result
    }

    fun lambdaValue(items: List<Boolean>) = items.map {
        if (it) {
            return@map 0
        } else {
            1
        }
    }

    fun chain(stop: Boolean, other: Boolean) {
        if (stop) {
            return
        } else if (other) {
            return
        } else {
            proceed()
        }
    }

    fun scoped(stop: Boolean) {
        if (stop) {
            return
        } else {
            val next = proceed()
            consume(next)
        }
    }

    fun commented(stop: Boolean) {
        if (stop) {
            return
        } else /* scoped */ {
            val next = proceed()
            consume(next)
        }
    }

    fun continues(stop: Boolean) {
        if (stop) {
            proceed()
        } else {
            fallback()
        }
    }
}
