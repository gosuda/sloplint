function global:Get-Data { 1 }
function ScRiPt:Parse-Data { 2 }
function local:Run-Task { 3 }
function New-Statement {
    function GLOBAL:Handle-Data { 4 }
}
if ($enabled) {
    . { function Process-Data { 5 } }
}
