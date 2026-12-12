proc walk*(items: seq[int]) =
  block outer:
    for item in items:
      if item > 0:
        case item
        of 1:
          when defined(debug):
            type
              ShapeKind = enum
                circle, square
              Shape = object
                case kind: ShapeKind
                of circle:
                  radius: float
                of square:
                  side: float
        else:
          discard
