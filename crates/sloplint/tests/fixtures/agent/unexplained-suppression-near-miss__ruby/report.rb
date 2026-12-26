# rubocop:disable Metrics/MethodLength -- one branch per report column
def build(rows)
  rows.map do |row|
    # Bad cells count as zero in the legacy export.
    # rubocop:todo Style/RescueModifier
    Integer(row) rescue 0
  end
end
# rubocop:enable Metrics/MethodLength
