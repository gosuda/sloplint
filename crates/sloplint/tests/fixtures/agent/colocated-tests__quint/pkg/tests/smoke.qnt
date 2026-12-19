module covered_test {
  import covered.* from "../covered"

  run doubleTest = assert(double(2) == 4)
}
