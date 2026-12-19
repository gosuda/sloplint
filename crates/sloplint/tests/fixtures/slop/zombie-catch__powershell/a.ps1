function Invoke-Empty($path) {
  try {
    Get-Item $path
  } catch {
  }
}

function Invoke-WithCleanup($resource) {
  try {
    $resource.Open()
  } catch { } finally {
    try { $resource.Close() } catch { }
    if ($resource) { try { $resource.Dispose() } catch { } }
    function Invoke-Later { try { Invoke-Work } catch { } }
    $later = { try { Invoke-Work } catch { } }
  }
  Invoke-Later
  & $later
}
