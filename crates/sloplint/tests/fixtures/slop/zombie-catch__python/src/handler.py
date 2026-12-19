def load(path):
    try:
        return open(path).read()
    except OSError:
        pass


def read(fetch, cause):
    import logging

    try:
        return fetch()
    except ValueError as err:
        logging.exception("invalid data")
        raise err from None
    except OSError as err:
        logging.exception("read failed")
        raise err from cause
    except (TypeError, ArithmeticError) as err:
        logging.exception("bad value")
        raise err
    except LookupError as err:
        logging.exception("missing key")
        raise (err) from cause
