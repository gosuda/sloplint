module.exports = {
  process(row) { return row.total; },
  handle: (row => row.id)
};
module.exports.helper = function readLabel(row) { return row.label; };
