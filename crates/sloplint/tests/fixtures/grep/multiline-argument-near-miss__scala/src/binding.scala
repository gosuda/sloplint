object Binding {
  def render(config: (String, String, String, String, String, String, String, String, String, String, String, String, String, String, String, String)): String = config._1

  def build(): String = {
    val out = render(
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
    out
  }

  def small(): String = {
    render(("a", "b"))
  }
}
