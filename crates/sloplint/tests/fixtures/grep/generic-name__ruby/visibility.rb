class Draft
  def handle; end
  private :handle
  def self.manage; end
  private_class_method :manage
  def manage; end
end
class Published
  def handle; end
end
