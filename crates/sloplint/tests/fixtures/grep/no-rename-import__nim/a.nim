import std/strutils as su
from std/os as platform import getEnv

echo su.strip(getEnv("HOME"))
