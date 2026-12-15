fun batch(ids: List<Int>) = run {
    // Step 1: Double the ids
    val rows = ids.map { it * 2 }
    // Step 2: Count them
    rows.size
}
