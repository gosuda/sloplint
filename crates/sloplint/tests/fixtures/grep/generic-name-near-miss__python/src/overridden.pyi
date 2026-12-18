import logging
from typing import overload, override

class AuditHandler(logging.Handler):
    @overload
    @override
    def handle(self, record: logging.LogRecord) -> bool: ...
    @overload
    def handle(self, record: None) -> bool: ...
