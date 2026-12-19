fun jumps(items: List<Int>) {
    outer@ for (item in items) {
        if (item == 0) break@outer else println(item)
        if (item < 0) { continue@outer } else println(item)
        if (item == 1) break else println(item)
    }
}

fun independentGuards(active: () -> Boolean, stop: Boolean) {
    while (active()) /* empty */ ;
    if (stop) return else println(1)
    while (active()) println(2)
    if (stop) return else println(3)
}
