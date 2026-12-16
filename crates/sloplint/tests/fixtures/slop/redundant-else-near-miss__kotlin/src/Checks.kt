class Checks {
    fun scopedDeclaration(stop: Boolean) {
        if (stop) {
            return
        } else {
            val value = read()
            consume(value)
        }
    }

    fun decisionChain(stop: Boolean, ready: Boolean) {
        if (stop) return
        else if (ready) return
        else proceed()
    }

    fun danglingElse(stop: Boolean, ready: Boolean) {
        while (ready)
            if (stop) return
            else proceed()
    }

    fun conditionalExit(stop: Boolean, ready: Boolean) {
        if (stop) {
            if (ready) return
        } else {
            proceed()
        }
    }

    fun namedCall(stop: Boolean) {
        if (stop) {
            fatal()
        } else {
            proceed()
        }
    }

    fun noElse(stop: Boolean) {
        if (stop) {
            return
        }
    }

    fun valuePosition(stop: Boolean): Int {
        val result = if (stop) {
            return 0
        } else {
            1
        }
        return result
    }

    private fun read(): Int = 1
    private fun consume(value: Int) {}
    private fun proceed() {}
    private fun fatal() {}
}
