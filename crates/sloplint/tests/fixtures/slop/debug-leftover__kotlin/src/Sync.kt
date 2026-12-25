package sync

fun total(items: List<Int>): Int {
    try {
        return items.size
    } catch (e: RuntimeException) {
        e.printStackTrace()
        e.cause?.printStackTrace()
        println("[DEBUG_LOG] items=$items")
        return 0
    }
}
