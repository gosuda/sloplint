class Gateway
  private
  def handle; end
  public :handle
  def perform; end
end

class QueueEntry
  def handle; end
  private :handle
  public :handle
  private :handle
  def self.process; end
  private_class_method :process
  public_class_method :process
end
