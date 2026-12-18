function Wait-Seconds($seconds) {
  Start-Sleep -Seconds $seconds
}
# Near-miss: the sleep is library code, so the test-only rule stays silent.
