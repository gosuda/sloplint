proc healthy*(x: int): int =
  ## Doubles `x`.
  #[ block #[ nested ]# comment ]#
  let c = 'a'
  x.apply do (y: int):
    echo y
  result = x * 2
