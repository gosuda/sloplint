function private:Get-Data { 1 }
function script:Get-InvoiceData { 2 }
function New-Statement {
    function local:Run-Task { 3 }
}
$formatter = {
    param($text)
    function Parse-Data { $text }
}
if ($enabled) {
    & { function Process-Data { 5 } }
}
