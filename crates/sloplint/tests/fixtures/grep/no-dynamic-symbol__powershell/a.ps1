function Invoke-Run($cmd) {
  Invoke-Expression $cmd
}

function Invoke-Fallback($cached, $cmd, $name) {
  $cached ?? (& $cmd -Name $name)
  $cached ?? (& 'Get-Command' -Name $name)
}
