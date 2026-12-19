def classify(code):
    match code:
        case 1:
            return "one"
        case 2:
            return "two"
        case _:
            return "other"


def retry_delay(error):
    match error:
        case None | FileNotFoundError():
            return 0
        case TimeoutError():
            return 10
        case ConnectionError():
            return 30
        case _:
            return 60


def describe_batch(errors):
    match errors:
        case TimeoutError() | ConnectionError(), _:
            return "pair"
        case [TimeoutError()] | [ConnectionError()]:
            return "single"
        case _:
            return "other"
