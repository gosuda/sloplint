fun bodies(items: List<Int>, active: Boolean, stop: Boolean) {
    for (item in items)
        if (stop) return else println(item)
    if (active) while (stop) /* ; */
        if (items.isEmpty()) return else println(items)
    if (stop) {
        while (active)
            return
    } else println(items)
    for (item in items) {
        if (stop) {
            for (value in items)
                continue
        } else println(item)
    }
}

fun escapedNames(items: List<Int>, stop: Boolean) {
    val `break` = 1
    val `continue` = 2
    for (item in items) {
        if (stop) `break` else println(item)
        if (stop) { `continue` } else println(item)
        if (stop) { next@ println(item) } else println(0)
    }
}
