<?php
function total(array $items): int {
    error_log("DEBUG: " . count($items));
    return count($items);
}

function debug(string $message): void {
    error_log("[DEBUG] " . $message);
}

function export(array $items): string {
    return var_export($items, true);
}
