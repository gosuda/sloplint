object Partial {
  def convert3(p: Raw3): Point3 = {
    Point3(x = p.x, y = p.y, z = p.z)
  }

  def convert4(p: Raw3, extra: Long): Point4 = {
    Point4(x = p.x, y = p.y, z = p.z, w = extra)
  }
}
final case class TicketRow(head: String, count: Int, zone: String, locked: Boolean) {
  def toLabel: Label = {
    Label(head = this.head, count = this.count, zone = this.zone, locked = this.locked)
  }
}
