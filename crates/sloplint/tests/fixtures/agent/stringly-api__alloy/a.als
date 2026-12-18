module tour/bounds

sig Reading {}

// three adjacent Int bounds a caller can swap
fun clamp[v, lo, hi: Int]: Int {
  v
}

// three adjacent String labels a caller can swap
fun tag[prefix, name, suffix: String]: String {
  name
}
