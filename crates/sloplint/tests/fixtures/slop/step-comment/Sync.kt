fun sync(ids: List<Int>): Int {
    // step1: 行を取得する
    val rows = ids.map { it * 2 }
    // step2: 件数を返す
    return rows.size
}
