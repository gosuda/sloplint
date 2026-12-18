test_documents_pause() {
  # sleep 5 would flake here; poll instead
  poll_until_ready
  echo "done"
}
