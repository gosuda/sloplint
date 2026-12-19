class Checks {
    fun returnEarly(stop: Boolean) {
        if (stop) {
            return
        } else {
            proceed()
        }
    }

    fun throwEarly(stop: Boolean) {
        if (stop) {
            throw IllegalArgumentException("invalid state")
        } else {
            proceed()
        }
    }

    fun loopEarly(stop: Boolean) {
        while (true) {
            if (stop) {
                break
            } else {
                proceed()
            }
            if (stop) {
                continue
            } else {
                proceed()
            }
        }
    }

    fun singleLine(stop: Boolean) {
        if (stop) return else proceed()
    }

    private fun proceed() {}
}
