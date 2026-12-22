fun types(event: Any): Int {
    return when (event) {
        is Long -> 1
        is String, is Char -> 2
        !is Number -> 3
        else -> 0
    }
}

fun oneConstantBesideTypes(event: Any): Int {
    return when (event) {
        Color.RED -> 1
        is Long -> 2
        is String -> 3
        else -> 0
    }
}
