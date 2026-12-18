Describe "Deploy" {
  It "polls until the service is ready" {
    # Start-Sleep 5 would flake here; poll instead
    $ready = Wait-ForService "deploy" -Timeout 30
    $ready | Should -BeTrue
  }

  It "binds abbreviated delay parameters and switches" {
    Start-Sleep -Sec 0
    sleep -MiLl:0
    Start-Sleep -Ver 0
    Start-Sleep -De 0
    Start-Sleep -vb -Debug:$false -Sec:0
    sleep -db 0
  }

  It "resolves named aliases before the cmdlet" {
    function Fake-Sleep { param($Seconds) }
    New-Alias -Value Fake-Sleep -Name "sTaRt-SlEeP"
    Start-Sleep 5
    Set-Alias sleep Start-Sleep -Force
    sleep 5
  }

  It "calls a rebound short name" {
    Set-Alias -Name 'SlEeP' -Value Write-Output -Force -WhatIf:$false -PassThru | Out-Null
    sleep 5
  }

  It "coerces zero numeric literals and strings without waiting" {
    Set-Alias -Name sleep -Value Start-Sleep -Force
    sleep 0x0
    Start-Sleep -Seconds 0x0
    Start-Sleep -Milliseconds 0x0
    Start-Sleep -Seconds '0'
    Start-Sleep -Milliseconds "0"
    sleep -ms:0X00
    Start-Sleep -Sec 0b0
    Start-Sleep -Milliseconds "0b0"
    Start-Sleep -Seconds ' 0.0e3 '
    Start-Sleep -Duration 0x0
    Start-Sleep -Milliseconds 0x0uL
    Start-Sleep -Seconds 0D
    Start-Sleep -Milliseconds 0kb
  }
}
