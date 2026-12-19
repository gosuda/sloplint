test_wait_for_worker() {
  sleep 5
  echo "done"
}

test_wait_for_retry() {
  sleep 0.5
  echo "retrying"
}

test_wait_for_path() {
  /bin/sleep 1
  echo "done"
}

test_wait_for_delays() {
  sleep "$1"
  sleep 0 1s
  sleep 0 "$1"
  sleep -- 0 1s
  sleep -- "$1"
  /bin/sleep -- 1
}

exit() { :; }

test_wait_for_background_heredocs() {
  cat <<'EOF' &
sleep 1
EOF
  sleep 1
  cat <<"EOF" & sleep 2
sleep 2
EOF
}
