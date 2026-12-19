function Get-Report {
    param([Parameter(Mandatory = $true)] $Name, [string] $Kind, $Count = 3)
    return "$Kind $Name $Count"
}
