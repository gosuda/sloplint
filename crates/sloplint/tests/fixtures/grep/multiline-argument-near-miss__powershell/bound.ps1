function Invoke-Build($x) {
  $targets = Deploy-Service @(
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p"
  )
}
# Near-miss: the long array binds to a named local, so the call reads on one line.
