import 'dart:io' hide sleep;

import 'package:test/test.dart';

import 'fake_sleep.dart';

class Sleeper {
  void sleep(Duration duration) {}
}

void main() {
  test('a method named sleep on another receiver', () {
    final sleeper = Sleeper();
    sleeper.sleep(const Duration(seconds: 1));
  });

  test('dart:io sleep hidden behind a fake', () {
    exitCode = 0;
    sleep(const Duration(seconds: 1));
  });
}
