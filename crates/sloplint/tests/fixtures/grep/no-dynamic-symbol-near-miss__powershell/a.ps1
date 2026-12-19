function Invoke-Run($path) {
  Get-Item $path
}

function Invoke-Expression($scriptText) {
  return $scriptText
}

function Invoke-PipelineStep($stepSuffix) {
  Invoke-Expression ('Invoke-Pipeline' + $stepSuffix)
}
