import 'dart:core';
import 'dart:core' as core;
import 'dart:io';
import 'dart:io' as io;

class Waiter {
  final void Function() wait;

  Waiter(void Function(Duration) sleep)
      : wait = (() => sleep(const Duration(seconds: 1)));

  Waiter.live() : wait = (() => sleep(const Duration(seconds: 1)));
}

extension Delay on Type {
  Duration get zero => const Duration(seconds: 1);
}

void main() {
  (io.sleep)((core.Duration).zero);
  io.sleep((core.Duration.zero));
  sleep(const Duration(seconds: 1));
  {
    final sleep = print;
    sleep(const Duration(seconds: 1));
  }
}
