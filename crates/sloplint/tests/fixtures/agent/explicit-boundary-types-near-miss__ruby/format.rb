# typed: strict
class Formatter
  extend T::Sig

  sig { params(text: String).returns(String) }
  def render(text)
    text.strip
  end

  private
  def trim(text)
    text.strip
  end
end
