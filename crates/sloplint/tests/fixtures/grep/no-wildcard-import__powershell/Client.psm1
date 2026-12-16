Import-Module "$PSScriptRoot/Tools.psm1" -Function '*'
Import-Module -Function * -Name ImportExcel
Import-Module "$PSScriptRoot/Tools.psm1" -Function @('Get-Count', '*')
Get-Count
