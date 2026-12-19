import 'dart:io' show exitCode, sleep;

import 'package:test/test.dart';

void main() {
  test('show combinator', () {
    exitCode = 0;
    sleep(const Duration(microseconds: 1000));
  });
}
