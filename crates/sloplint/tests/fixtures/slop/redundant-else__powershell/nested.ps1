function Get-Nested($x, $y) {
  if ($x -eq 1) {
    return "one"
  } else {
    if ($y -eq 2) {
      return "two"
    }
    return "other"
  }
}

function Get-Number($c) {
  if ($c) {
    return 1
  } else {
    2
  }
}

function Get-Subexpression($c) {
  $x = $(if ($c) {
    return 1
  } else {
    2
  })
  "$x!"
}
