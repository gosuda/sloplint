import std/os

proc artifacts(): string =
  getCurrentDir() / "artifacts"

proc outputPath(name: string): string =
  artifacts() / name

proc prepare() =
  createDir(artifacts())

proc compileApp(name: string) =
  prepare()
  let destination = outputPath(name)
  echo "Writing binary: ", destination
  switch("out", destination)
  switch("opt", "speed")
  switch("threads", "on")
  switch("warnings", "on")
  switch("hints", "off")

compileApp("demo")
