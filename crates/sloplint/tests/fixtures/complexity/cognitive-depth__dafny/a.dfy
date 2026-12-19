method M(a: bool, b: bool, c: bool, d: bool, e: bool, f: bool, g: bool) returns (r: int)
{
  if a {
    if b {
      if c {
        if d {
          if e {
            if f {
              if g {
                r := 1;
              } else {
                r := 2;
              }
            }
          }
        }
      }
    }
  }
  r := 0;
}
