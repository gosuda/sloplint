import 'dart:core' as core;
import 'dart:core';
import 'dart:io' as io show sleep;

import 'package:test/test.dart';

void main() {
  test('prefixed core duration', () {
    io.sleep(const core.Duration(seconds: 2));
  });
}
