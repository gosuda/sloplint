package sync

import java.io.PrintWriter

fun total(items: List<Int>, out: PrintWriter): Int {
    try {
        return items.size
    } catch (e: RuntimeException) {
        e.printStackTrace(out)
        println("total failed for $items")
        return 0
    }
}

fun debug(message: String) {
    println("[DEBUG] $message")
}

fun main() {
    try {
        total(emptyList(), PrintWriter(System.out))
    } catch (e: RuntimeException) {
        e.printStackTrace()
    }
}
