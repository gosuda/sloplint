import socketserver


class EchoHandler(socketserver.BaseRequestHandler):
    def process(self) -> None:
        return None


class Engine:
    class Stage:
        def handle(self) -> None:
            return None
