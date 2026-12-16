import 'dart:io' as io;
import 'dart:io';

import 'package:test/test.dart';

void main() {
  test('prefixed sleep', () {
    io.sleep(const Duration(milliseconds: 10));
  });

  test('unprefixed sleep', () {
    sleep(Duration(seconds: 1));
  });

  test('one whole millisecond', () {
    sleep(const Duration(milliseconds: 2, microseconds: -1000));
  });

  test('unknown delay', () {
    final delay = Duration(milliseconds: int.parse('5'));
    sleep(delay);
  });

  test('loop variable scope ends with the loop', () {
    for (final sleep in <void Function()>[]) {
      sleep();
    }
    sleep(const Duration(milliseconds: 5));
  });

  test('catch binding scope ends with the clause', () {
    try {
      throw StateError('retry');
    } on StateError catch (sleep) {
      print(sleep);
    }
    sleep(const Duration(milliseconds: 5));
  });

  test('pattern variable binds only the matching branch', () {
    final Object hook = 1;
    if (hook case final int sleep) {
      print(sleep);
    } else {
      sleep(const Duration(milliseconds: 5));
    }
  });
}
