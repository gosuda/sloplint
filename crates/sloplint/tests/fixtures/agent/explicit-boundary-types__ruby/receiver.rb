# typed: strict
class PlainRenderer
  extend T::Sig
  builder.sig { params(text: String).returns(String) }
  def render(text)
    text.strip
  end
end
