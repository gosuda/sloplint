module Probe {
  pure def greet(name: str, loud: bool): str = render_greeting(name, loud)
  pure def render_greeting(name: str, loud: bool): str = name
  pure def successor(x: int): int = x + 1
  pure def grouped(x: int): int = ((successor(x)))
  pure def adjust(x: int): int = ((successor(x) + 1))
  pure def adjustArgument(x: int): int = ((successor(x + 1)))
  pure val groupedLambda = Set(1).map(x => (successor(x)))
}
