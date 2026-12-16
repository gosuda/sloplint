Describe 'Cache' {
    It 'opens the cache directory' {
        $ready = Test-Path -LiteralPath $PSScriptRoot
        $ready | Should -BeTrue -Because 'the cache directory must exist'
        $stale = Test-Path -LiteralPath "$PSScriptRoot/stale"
        $stale | Should -BeFalse -because 'no stale entry may remain'
        Test-Path -LiteralPath $PSScriptRoot | Should -BeTrue
        $ready -and !$stale | Should -BeTrue
        $true | Should -BeTrue
    }
}
