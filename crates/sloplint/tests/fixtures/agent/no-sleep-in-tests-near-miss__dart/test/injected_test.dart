import 'dart:io';
import 'dart:io' as io;

class Recorder {
  int sleep(Duration delay) => delay.inMilliseconds;
}

class Runner {
  final int tick;

  Runner(void Function(Duration) sleep) : tick = 0 {
    sleep(const Duration(seconds: 1));
  }

  factory Runner.fake(void Function(Duration) sleep) {
    sleep(const Duration(seconds: 1));
    return Runner(sleep);
  }

  Runner.record(Recorder io) : tick = io.sleep(const Duration(seconds: 1));

  Runner.redirect({required int Function(Duration) sleep})
      : this.at(sleep(const Duration(seconds: 1)));

  Runner.at(this.tick);
}

void main() {
  sleep(Duration.zero);
  io.sleep(Duration.zero);
}
