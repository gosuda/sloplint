import 'dart:core' as core;
import 'dart:core';
import 'dart:io' as io;
import 'dart:io';

import 'package:test/test.dart';

void main() {
  test('zero durations return immediately', () {
    sleep(Duration.zero);
    sleep(.zero);
    io.sleep(const Duration());
    io.sleep(core.Duration.zero);
    sleep(const Duration(seconds: 1, milliseconds: -1000));
    sleep(Duration(microseconds: 0x3E7));
    io.sleep(const core.Duration(microseconds: 999));
    sleep(const .new(milliseconds: 0));
  });

  test('negative durations throw before waiting', () {
    sleep(Duration(milliseconds: -5));
    sleep(new Duration(hours: -(1)));
  });
}
