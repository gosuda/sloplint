import 'dart:io';

class Clock(void Function(Duration) sleep) {
  final wait = () => sleep(const Duration(seconds: 1));
  final void Function() pause;

  this : pause = (() => sleep(const Duration(seconds: 1))) {
    sleep(const Duration(seconds: 1));
  }
}

class Initializer(int Function(Duration) sleep) {
  final int tick;
  this : tick = sleep(const Duration(seconds: 1));
}

class Fixed(final void Function(Duration) sleep) {
  void wait() => sleep(const Duration(seconds: 1));
}

class Mutable(var void Function(Duration) sleep) {
  void wait() => sleep(const Duration(seconds: 1));
}

class Zero(Object Duration) {
  void wait() => sleep(Duration.zero);
}

class Initializing(this.sleep) {
  final void Function(Duration) sleep;
  void wait() => sleep(const Duration(seconds: 1));
}

void main() {}
