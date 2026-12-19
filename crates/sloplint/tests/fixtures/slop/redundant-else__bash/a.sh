check_value() {
  if [ -z "$1" ]; then
    return 1
  else
    echo "present"
  fi
}

stop_service() {
  if [ "$1" = "stop" ]; then
    exit 0
  else
    echo "running"
  fi
}

drain_queue() {
  for job in "$@"; do
    if [ "$job" = "done" ]; then
      break
    else
      echo "waiting for $job"
    fi
  done
}

sleep() { :; }

process_jobs() {
  for job in "$@"; do
    if [ -z "$job" ]; then
      continue
    else
      echo "$job"
    fi
  done
}
