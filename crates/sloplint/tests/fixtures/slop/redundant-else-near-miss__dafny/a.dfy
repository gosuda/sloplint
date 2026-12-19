method Chain(x: int) returns (r: int)
{
  if x > 0 {
    return 1;
  } else if x < 0 {
    return -1;
  } else {
    return 0;
  }
}

method Scoped(x: int) returns (r: int)
{
  if x > 0 {
    return 1;
  } else {
    var y := x * 2;
    return y;
  }
}

method NoElse(x: int) returns (r: int)
{
  if x > 0 {
    return 1;
  }
  return 0;
}

method NoReturn(x: int) returns (r: int)
{
  if x > 0 {
    r := 1;
  } else {
    r := 0;
  }
  return r;
}
