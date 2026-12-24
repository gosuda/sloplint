interface Source {
    fun name(): String = TODO("optional")
}

fun load(entries: Map<String, String>, key: String): String? = entries[key]

fun missingFeature(what: String): IllegalStateException =
    IllegalStateException("$what is not implemented")

fun notImplemented(): Nothing = throw NotImplementedError()

fun unsupported(): Exception = java.lang.IllegalStateException("not implemented")

fun remove(key: String) {
    throw UnsupportedOperationException()
}
