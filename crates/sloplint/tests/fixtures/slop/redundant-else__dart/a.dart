int clampScore(int score) {
  if (score < 0) {
    return 0;
  } else {
    return score;
  }
}

int requirePositive(int value) {
  if (value <= 0) {
    throw StateError('value must be positive');
  } else {
    return value;
  }
}

int findFirstNegative(List<int> values) {
  var found = 0;
  for (final value in values) {
    if (value < 0) {
      found = value;
      break;
    } else {
      continue;
    }
  }
  return found;
}

int skipZero(List<int> values) {
  var total = 0;
  for (final value in values) {
    if (value == 0) continue;
    else total += value;
  }
  return total;
}

String label(int code) {
  if (code < 0) return 'negative';
  else return 'non-negative';
}
