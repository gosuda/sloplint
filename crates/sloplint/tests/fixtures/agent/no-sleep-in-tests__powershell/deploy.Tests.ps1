Describe "Deploy" {
  It "waits for the service to start" {
    Start-Service "deploy"
    Start-Sleep -Seconds 5
    (Get-Service "deploy").Status | Should -Be "Running"
  }

  It "retries with the sleep alias" {
    sleep 2
    (Get-Service "deploy").Status | Should -Be "Running"
  }

  It "sleeps only before binding and after removing an alias" {
    function Fake-Sleep { param($Seconds) }
    Start-Sleep 1
    Set-Alias Start-Sleep Fake-Sleep
    Start-Sleep 5
    Remove-Alias Start-Sleep
    Start-Sleep 2
  }

  It "keeps real waits in a separate scope" {
    Set-Alias -Name pause -Value Start-Sleep
    Start-Sleep 3
    Set-Alias -Name sleep -Value Start-Sleep -Force
    sleep 4
    Set-Alias Start-Sleep Write-Output -WhatIf
    Start-Sleep 5
  }

  It "recognizes the short name only while the alias is bound" {
    Set-Alias -Name sleep -Value Start-Sleep -Force
    sleep -Milliseconds 1
    Remove-Alias -Name 'sLeEp' -Force
    sleep -Milliseconds 1
    Start-Sleep -Milliseconds 1
    Set-Alias sleep Start-Sleep -Force
    sleep -Milliseconds 1
    $target = 'Start-Sleep'
    Set-Alias sleep $target -Force
    sleep -Milliseconds 1
  }

  It "distinguishes a fallback wait from fallback values" {
    $null ?? (Start-Sleep -Milliseconds 1)
    $null ?? 1
    $null ?? 'Start-Sleep'
  }
}
