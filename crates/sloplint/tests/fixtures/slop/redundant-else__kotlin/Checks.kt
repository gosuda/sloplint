class Checks {
    fun returnEarly(stop: Boolean) {
        if (stop) {
            return
        } else {
            proceed()
        }
    }

    fun rejectEarly(stop: Boolean) {
        if (stop) throw IllegalStateException("invalid state") else proceed()
    }

    fun loopEarly(stop: Boolean) {
        while (true) {
            if (stop) {
                break
            } else {
                proceed()
            }
        }
    }
}
