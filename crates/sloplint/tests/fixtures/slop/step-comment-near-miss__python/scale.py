def scale(x):
    # 1.5 is the default ratio
    ratio = 1.5
    # 2.0 caps it
    return min(x * ratio, 2.0)
