load_data() {
  echo "oops"
  echo "$1"
}

log_status() {
  echo <<'EOF' "$1"
Load completed
EOF
  echo <<'EOF' "Load completed"
echo "$1"
EOF
}
