module qualified
private open util/boolean as std

sig Bool {}

pred toggle[a, b: one std/Bool] {
  a in std/True implies b in std/False
}
