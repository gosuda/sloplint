load() {
  echo "${name}"
  echo "$1"
}
eval() {
  printf '%s\n' "$1"
}
eval "$statement"
