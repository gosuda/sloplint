function New-Order {
    param(
        [string]$First,
        [string]$Second,
        [string]$Third
    )
    "$First $Second $Third"
}

function Format-Address {
    param(
        [string]$City,
        [STRING]$Region,
        [System.String]$Street
    )
    "$Street, $City, $Region"
}

function Format-AddressList {
    param(
        [string]$City,
        [STRING]$Region,
        [string[]]$Streets
    )
    foreach ($Street in $Streets) {
        "$Street, $City, $Region"
    }
}

function Format-Point {
    param(
        [int]$X,
        [Int32]$Y,
        [System.Int32]$Z
    )
    "($X, $Y, $Z)"
}

function Format-ByteCounts {
    param(
        [long]$Read,
        [Int64]$Written,
        [System.Int64]$Skipped
    )
    "Read: $Read, written: $Written, skipped: $Skipped"
}

function Format-Permissions {
    param(
        [bool]$Read,
        [Boolean]$Write,
        [System.Boolean]$Execute
    )
    "Read: $Read, write: $Write, execute: $Execute"
}

function Format-ArchiveOptions {
    param(
        [switch]$Compress,
        [SWITCH]$Encrypt,
        [System.Management.Automation.SwitchParameter]$Verify
    )
    "Compress: $Compress, encrypt: $Encrypt, verify: $Verify"
}

function Format-BlockRange {
    param(
        [int]$First,
        [Int32]$Count,
        [System.Int64]$ByteOffset
    )
    "First: $First, count: $Count, offset: $ByteOffset"
}

function Format-AccessPolicy {
    param(
        [bool]$Read,
        [Boolean]$Write,
        [switch]$Force
    )
    "Read: $Read, write: $Write, force: $Force"
}
