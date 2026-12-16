module Mixed {
  import Bridge from "./view"
  export Bridge.*
  pure val doubled = 2 * Bridge::width
}
