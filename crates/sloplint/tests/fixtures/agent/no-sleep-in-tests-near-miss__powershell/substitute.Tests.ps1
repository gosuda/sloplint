Describe "Clock substitute" {
  It "calls a local function instead of the cmdlet" {
    function sTaRt-SlEeP { param($Seconds) }
    Start-Sleep 5
  }
}
