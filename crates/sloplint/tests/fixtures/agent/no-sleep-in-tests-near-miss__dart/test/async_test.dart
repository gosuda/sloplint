import 'dart:async';
import 'dart:io';

import 'package:test/test.dart';

void main() {
  test('asynchronous delays yield to the event loop', () async {
    await Future<void>.delayed(const Duration(milliseconds: 10));
    await Future.delayed(const Duration(seconds: 1), stdout.flush);
    Timer(const Duration(milliseconds: 10), () {});
  });
}
