def build(name):
    native.filegroup(name = name, srcs = native.glob(["*.txt"]))
