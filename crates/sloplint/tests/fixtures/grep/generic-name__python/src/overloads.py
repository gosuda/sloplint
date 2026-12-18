import typing
from typing import Protocol, overload


@overload
def handle(value: int) -> int: ...
@typing.overload
def handle(value: str) -> str: ...
def handle(value: int | str) -> int | str:
    return value


class Router:
    @staticmethod
    @overload
    def util(value: int) -> int: ...
    @staticmethod
    @overload
    def util(value: str) -> str: ...
    @staticmethod
    def util(value: int | str) -> int | str:
        return value


class Reader(Protocol):
    @overload
    def process(self, value: int) -> int: ...
    @overload
    def process(self, value: str) -> str: ...


def process(value: object) -> object:
    return value
