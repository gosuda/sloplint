class Draft
  def handle; end
  private :handle
  private_class_method def self.manage; end
end
class Published
  def handle; end
  private "handle"
end
