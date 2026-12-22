fun describeSignal(signal: Signal): String {
    return when (signal) {
        Color.RED -> "red"
        Color.GREEN -> "green"
        is Sound -> "sound"
        else -> "other"
    }
}
