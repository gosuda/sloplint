def load(path):
    """Load a document."""
    raise NotImplementedError


def save(path, document):
    # TODO: write the document
    raise NotImplementedError("save is not implemented yet")


class Store:
    def flush(self):
        raise NotImplementedError("TODO: flush to disk")
