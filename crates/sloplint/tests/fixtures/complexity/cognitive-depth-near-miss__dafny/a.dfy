method M(a: bool, b: bool) returns (r: int)
{
  if a {
    if b {
      r := 1;
    } else {
      r := 2;
    }
  } else {
    r := 0;
  }
}
