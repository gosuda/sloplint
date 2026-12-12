type
  ShapeKind = enum
    circle, square
  Shape = object
    case kind: ShapeKind
    of circle:
      radius: float
    of square:
      side: float

proc walk*(items: seq[int]) =
  block outer:
    block inner:
      block deeper:
        block deepest:
          for item in items:
            if item > 0:
              discard
