def route(origin: str, via: int, destination: str) -> str:
    return "{} via {} to {}".format(origin, via, destination)

def route_named(origin: str, *, via: str, destination: str) -> str:
    return "{} via {} to {}".format(origin, via, destination)

def route_home(origin: str, via: str, destination: str = "home") -> str:
    return "{} via {} to {}".format(origin, via, destination)

def route_any(origin, via, destination):
    return "{} via {} to {}".format(origin, via, destination)
