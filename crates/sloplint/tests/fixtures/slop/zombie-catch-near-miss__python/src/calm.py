try:
    import optional_dep
    HAS_OPT = True
except ImportError:
    HAS_OPT = False


class Resource:
    def __del__(self):
        try:
            self.close()
        except OSError:
            pass


def translate(fetch, replacement):
    import logging

    try:
        return fetch()
    except OSError as err:
        logging.exception("read failed")
        raise replacement from err
    except LookupError as err:
        logging.exception("missing data")
        raise RuntimeError("lookup failed") from err
    except ValueError as err:
        raise err from None
