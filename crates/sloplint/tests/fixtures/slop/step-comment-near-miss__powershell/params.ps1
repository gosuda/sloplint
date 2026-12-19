function Get-Total {
    param(
        # 1. the base amount
        $Base,
        # 2. the tax rate
        $Rate
    )
    $Base * (1 + $Rate)
}
