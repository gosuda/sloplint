object Renderer {
  def render(config: (String, String, String, String, String, String, String, String, String, String, String, String, String, String, String, String)): String = config._1

  def build(): String = {
    render(
      (
        "alpha",
        "bravo",
        "charlie",
        "delta",
        "echo",
        "foxtrot",
        "golf",
        "hotel",
        "india",
        "juliet",
        "kilo",
        "lima",
        "mike",
        "november",
        "oscar",
        "papa"
      )
    )
  }

  def small(): String = {
    render2(("a", "b"))
  }

  def render2(pair: (String, String)): String = pair._1
}
