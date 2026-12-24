from . import errors


class Reader:
    def read(self, path):
        """Subclasses return the document at path."""
        raise NotImplementedError

    def close(self):
        pass


def not_implemented(feature):
    return RuntimeError(f"{feature} is not implemented")


def store_error():
    return errors.StoreError("not implemented")


def load(path, log):
    log("load is not implemented for remote paths")
    return open(path)
