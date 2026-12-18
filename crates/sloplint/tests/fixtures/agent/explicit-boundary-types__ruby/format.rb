# typed: strict
class Formatter
  extend T::Sig

  def render(text)
    text.strip
  end
end
