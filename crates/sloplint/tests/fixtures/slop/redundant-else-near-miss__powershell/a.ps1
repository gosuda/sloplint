function Get-State($x) {
  if ($x -eq 1) {
    $label = "one"
  } else {
    $label = "other"
  }
  return $label
}
# Near-miss: the then-branch falls through to a shared return, so else separates paths.

function Get-Number($c) {
  $x = if ($c) {
    return 1
  } else {
    2
  }
  "$x!"
}

function Get-Entry($c) {
  $entry = @{
    Value = if ($c) {
      throw "missing"
    } else {
      2
    }
  }
  $entry.Value
}
