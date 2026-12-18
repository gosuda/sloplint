Import-Module "$PSScriptRoot/Bridge.psm1" -Function Get-Size
Import-Module "$PSScriptRoot/Tools.psm1" -Function Get-Name
Export-ModuleMember -Function Get-Name
