def total(prices):
    # Refunds are negative, so they stay in the sum.
    result = 0
    for price in prices:
        result += price
    # Same as sum(prices) for a list.
    return result
