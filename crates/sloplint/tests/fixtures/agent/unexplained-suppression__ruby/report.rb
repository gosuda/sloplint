# rubocop:disable Metrics/MethodLength
def build(rows)
  rows.map do |row|
    # rubocop:todo Style/RescueModifier
    Integer(row) rescue 0
  end
end
# rubocop:enable Metrics/MethodLength
