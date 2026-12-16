function Get-State($x) {
  if ($x -eq 1) {
    return "one"
  } else {
    return "other"
  }
}

function Stop-Worker($name) {
  if ($name -eq "") {
    throw "name is required"
  } else {
    Stop-Service $name
  }
}

function Drain-Queue($jobs) {
  foreach ($job in $jobs) {
    if ($job -eq "done") {
      break
    } else {
      Receive-Job $job
    }
  }
}
