import 'dart:io';

class Wait {
  Wait(Duration duration);
}

typedef sleep = Wait;

void main() {
  print(sleep(const Duration(seconds: 1)).runtimeType);
  print(exitCode);
}
