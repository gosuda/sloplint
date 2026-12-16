fun sync(ids: List<Int>): Int {
    // step1: 行を取得する
    val rows = ids.map { it * 2 }
    // step2: 件数を返す
    return rows.size
}

class Store(val size: Int) {
    constructor(ids: List<Int>) : this(ids.size) {
        // Step 1: validate
        require(ids.isNotEmpty())
        // Step 2: log
        println(ids)
    }
}
