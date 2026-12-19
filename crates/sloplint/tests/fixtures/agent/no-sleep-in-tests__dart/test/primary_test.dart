import 'dart:io';
import 'dart:io' as io;

class Clock(void Function(Duration) sleep) {
  void wait() => sleep(const Duration(seconds: 1));
  static void pause() => sleep(const Duration(seconds: 1));
  late final delayed = () => sleep(const Duration(seconds: 1));
  static final shared = () => sleep(const Duration(seconds: 1));
}

class Prefixed({required Object io}) {
  void wait() => io.sleep(const Duration(seconds: 1));
}

enum const Alarm(void Function(Duration) sleep) {
  first(print);

  void wait() => sleep(const Duration(seconds: 1));
}

class Forwarded(super.sleep) extends Clock {
  void wait() => sleep(const Duration(seconds: 1));
}

void main() {}
