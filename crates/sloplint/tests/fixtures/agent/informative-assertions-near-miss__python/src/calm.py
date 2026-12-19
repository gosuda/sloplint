def check_equal(a, b):
    assert a == b


def check_ready(ready):
    assert ready, "service must be ready"


def check_pair(left, right):
    assert (left == right), "values differ"


def check_bounded(value, limit):
    assert (value < limit)
