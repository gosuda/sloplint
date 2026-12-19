Describe "Retry timing" {
  It "uses named and positional delays" {
    function Start-Sleeping { param($Seconds) }
    Start-Sleep -Seconds 0
    Start-Sleep 0
    sleep -Milliseconds 0
    Start-Sleep -sEcOnDs:0.0
    Start-Sleep -Seconds $delay
    sleep -Milliseconds 1
    Start-Sleep -ErrorAction 0 -Seconds 3
    Start-Sleep -Sec 2
    sleep -MiLl:1
    Start-Sleep -Ver -Sec $delay
    Start-Sleep -Debug:$false -ErrorAction 0 -Sec:2
  }

  It "distinguishes zero TimeSpans from positive and unknown durations" {
    Start-Sleep -Duration '0:00:00'
    Start-Sleep -tS:"00:00:00.0000000"
    Start-Sleep -Du '0.00:00:00'
    Start-Sleep -Duration ([TimeSpan]::Zero)
    Start-Sleep -ErrorAction Stop -Duration 0
    Start-Sleep ([System.TimeSpan]::Zero)
    Start-Sleep -Duration '0:00:01'
    Start-Sleep -ts ([TimeSpan]::FromMilliseconds(1))
    Start-Sleep -ErrorAction 0 -Duration $duration
    Start-Sleep -Du "00:00:00.001"
  }

  It "keeps nonzero digits and interpolated delays" {
    Set-Alias -Name sleep -Value Start-Sleep -Force
    Start-Sleep -Milliseconds 0x0D
    sleep -Milliseconds 0b01
    Start-Sleep -Milliseconds '0x1'
    Start-Sleep -Seconds '0.01'
    Start-Sleep -Seconds "0$delay"
    Start-Sleep -ErrorAction 0 -Milliseconds 0X10
  }
}
