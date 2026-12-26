package sync

import java.io.PrintWriter

object App {
    @JvmStatic
    fun main(args: Array<String>) {
        try {
            total(emptyList(), PrintWriter(System.out))
        } catch (e: RuntimeException) {
            e.printStackTrace()
        }
    }
}
