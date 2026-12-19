using module Az.Accounts
Import-Module "$PSScriptRoot/Tools.psm1" -Function Get-Count
Import-Module ImportExcel
Import-Module -Name SqlServer -Cmdlet Invoke-Sqlcmd
function Get-Report {
    Import-Module -Name ImportExcel -Function '*'
    Get-Count
}
