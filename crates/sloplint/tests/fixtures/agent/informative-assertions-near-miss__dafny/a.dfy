method M(x: int, y: int)
{
  expect x > 0, "must stay positive";
  expect x == y, "equal inputs";
  assert x >= 0;
}
