import socketserver
from typing import override


class EchoHandler(socketserver.BaseRequestHandler):
    @override
    def handle(self) -> None:
        return None


class _Engine:
    class Stage:
        def process(self) -> None:
            return None
