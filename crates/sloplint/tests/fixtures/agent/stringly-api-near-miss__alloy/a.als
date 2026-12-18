module tour/bounds

sig Reading {}

// two adjacent Int bounds stay below the three-parameter rung
fun within[v, lo: Int]: Int {
  v
}

// a relation parameter breaks the run of Int parameters
fun between[a: Int, edges: Reading -> Reading, b: Int, c: Int]: Int {
  a
}

// a private fun is not part of the callable API
private fun hidden[a, b, c: Int]: Int {
  a
}
