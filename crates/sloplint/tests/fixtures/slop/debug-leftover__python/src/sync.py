import pdb


def total(items):
    breakpoint()
    pdb.set_trace()
    print("DEBUG:", items)
    print(f"[DEBUG] {len(items)} items")
    print(
        # temporary
        "DEBUG:",
        items,
    )
    return len(items)
