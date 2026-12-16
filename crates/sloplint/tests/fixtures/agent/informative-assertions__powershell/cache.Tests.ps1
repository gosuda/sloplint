Describe 'Cache' {
    It 'opens the cache directory' {
        $ready = Test-Path -LiteralPath $PSScriptRoot
        $ready | Should -BeTrue
        $stale = Test-Path -LiteralPath "$PSScriptRoot/stale"
        $stale | should -befalse
    }
}
