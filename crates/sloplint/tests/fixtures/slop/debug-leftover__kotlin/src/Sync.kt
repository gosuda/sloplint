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

class Config

fun main(config: Config) {
    try {
        total(emptyList(), PrintWriter(System.out))
    } catch (e: RuntimeException) {
        e.printStackTrace()
    }
}

object BadApp {
    @JvmStatic
    fun main(args: Array<String>) = try {
        println("sync")
    } catch (e: RuntimeException) {
        e.printStackTrace()
    }
}

object RunApp {
    @JvmStatic
    fun main(args: Array<String>) = run {
        try {
            println("run")
        } catch (e: Exception) {
            e.printStackTrace()
        }
    }
}
