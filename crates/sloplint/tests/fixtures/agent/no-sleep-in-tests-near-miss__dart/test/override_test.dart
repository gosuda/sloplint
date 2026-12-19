import 'dart:io' as clock;
import 'dart:io' if (dart.library.js_interop) 'fake_sleep.dart' as platform;
import 'dart:io';

import 'package:test/test.dart';

import 'fake_sleep.dart' as clock;
import 'fake_sleep.dart' show sleep;

void main() {
  test('a package declaration wins over the platform library', () {
    sleep(const Duration(seconds: 1));
    clock.sleep(const Duration(seconds: 1));
  });

  test('a conditional import binds per platform', () {
    platform.sleep(const Duration(seconds: 1));
  });
}
