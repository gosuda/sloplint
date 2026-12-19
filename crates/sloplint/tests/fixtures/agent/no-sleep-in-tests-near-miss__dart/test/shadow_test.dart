import 'dart:io' as io;
import 'dart:io';

import 'package:test/test.dart';

class FakeClock {
  final List<Duration> waits = [];

  void sleep(Duration duration) => waits.add(duration);

  void settle() => sleep(const Duration(seconds: 1));
}

void main() {
  test('local function', () {
    void sleep(Duration duration) {}
    sleep(const Duration(seconds: 1));
  });

  test('callback parameter', () {
    void run(void Function(Duration) sleep) => sleep(const Duration(seconds: 1));
    run(print);
  });

  test('closure parameter', () {
    [print].forEach((sleep) => sleep(const Duration(seconds: 1)));
  });

  test('loop variable', () {
    for (final sleep in [print]) {
      sleep(const Duration(seconds: 1));
    }
  });

  test('catch binding', () {
    try {
      throw print;
    } on Function catch (sleep) {
      sleep(const Duration(seconds: 1));
    }
  });

  test('pattern variable', () {
    final Object hook = print;
    if (hook case final void Function(Object?) sleep) {
      sleep(const Duration(seconds: 1));
    }
  });

  test('destructured local', () {
    final (sleep, _) = (print, 0);
    sleep(const Duration(seconds: 1));
  });

  test('prefix shadowed by a local', () {
    final io = FakeClock();
    io.sleep(const Duration(seconds: 1));
  });
}
