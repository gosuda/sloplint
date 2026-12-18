int classify(int value) {
  if (value < 0) {
    return -1;
  } else if (value == 0) {
    return 0;
  } else {
    return 1;
  }
}

int maybeReady(bool stop, bool ready) {
  if (stop) {
    if (ready) {
      return 1;
    }
  } else {
    return 0;
  }
  return -1;
}

int scoped(bool stop) {
  if (stop) {
    return 1;
  } else {
    var note = 'waiting';
    return note.length;
  }
}

int emptyBranch(bool stop) {
  if (stop) {
    return 1;
  } else {}
  return 0;
}

void announce(bool stop) {
  if (stop) {
    print('stopping');
  } else {
    print('going');
  }
}

int describe(Object value) {
  if (value case int number) {
    return number;
  } else {
    return -1;
  }
}
