def settle_ledger(rows):
    def process(row):
        return row.amount

    return [process(row) for row in rows]
