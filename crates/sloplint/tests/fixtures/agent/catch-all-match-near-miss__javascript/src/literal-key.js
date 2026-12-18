// Near-miss: a single member case is one variant, not a closed variant set.
export function label(d) {
  switch (d) {
    case Direction.UP:
      return "up";
    default:
      return "other";
  }
}

// Near-miss: the scrutinee is a call result, not a named enum-like value.
export function size(items) {
  switch (items.length + 1) {
    case Direction.UP:
      return "up";
    case Direction.DOWN:
      return "down";
    default:
      return "other";
  }
}
