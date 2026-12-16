method Classify(x: int) returns (r: int)
{
  if x > 0 {
    return 1;
  } else {
    return 0;
  }
}

method Floor(v: int) returns (r: int)
{
  if v < 0 {
    return -1;
  } else {
    r := v * 2;
    return r;
  }
}
