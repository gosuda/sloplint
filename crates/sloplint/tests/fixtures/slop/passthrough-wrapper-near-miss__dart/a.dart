int forward(int x, int y) => add(y, x);

int add(int a, int b) => a + b;

int apply(int Function(int) callback) {
  int forwardValue(int value) => callback(value);
  return forwardValue(3);
}
