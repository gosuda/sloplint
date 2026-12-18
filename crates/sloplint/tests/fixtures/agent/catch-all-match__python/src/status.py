class Status:
    ACTIVE = "active"
    IDLE = "idle"


def describe(status):
    match status:
        case Status.ACTIVE:
            return "active"
        case Status.IDLE:
            return "idle"
        case _:
            return "other"


def is_known(status):
    match status:
        case Status.ACTIVE | Status.IDLE:
            return True
        case _:
            return False


def retry_reason(error):
    match error:
        case (TimeoutError() | ConnectionError()) as failure:
            return str(failure)
        case _:
            return None

