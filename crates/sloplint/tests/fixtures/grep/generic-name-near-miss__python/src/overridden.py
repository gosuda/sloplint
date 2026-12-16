import logging
from typing import overload, override


class AuditHandler(logging.Handler):
    @overload
    def handle(self, record: logging.LogRecord) -> bool: ...
    @overload
    def handle(self, record: None) -> bool: ...
    @override
    def handle(self, record: logging.LogRecord | None) -> bool:
        return record is not None
