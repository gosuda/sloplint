using module Az.Accounts
using module 'Az.Storage'
using module ImportExcel
using module SqlServer
using module PSWindowsUpdate
using module Posh-SSH
using module MicrosoftTeams
using module Microsoft.PowerShell.Archive
using namespace System.Text
Import-Module PSFramework
Import-Module PSScriptAnalyzer
Import-Module AWS.Tools.S3
Import-Module PnP.PowerShell
Import-Module dbatools
Import-Module Microsoft.Graph.Users
Import-Module ExchangeOnlineManagement
Import-Module -Name 'AZ.ACCOUNTS'
Import-Module Microsoft.PowerShell.Utility
Import-Module cimcmdlets
Import-Module PackageManagement
Import-Module PSDiagnostics
Import-Module ThreadJob
Import-Module PowerShellGet
Import-Module './Store.psm1'
Import-Module "$PSScriptRoot/Queue.psm1"
Import-Module "$provider.Accounts"
Import-Module -Name $module
function Connect-Service {
    Import-Module VMware.PowerCLI
}
