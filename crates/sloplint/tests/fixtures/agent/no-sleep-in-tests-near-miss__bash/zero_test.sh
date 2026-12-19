test_zero_delay() {
  sleep 0
  sleep 0.0
  sleep '0s'
  sleep "0.00m"
  /bin/sleep .0h
  sleep 0d 0s
  sleep -- 0
  /bin/sleep -- 0s 0.0
  sleep '--' "0"
}
