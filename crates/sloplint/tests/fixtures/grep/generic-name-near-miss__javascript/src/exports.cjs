module.exports = {
  readSku: function process(row) { return row.sku; },
  tools: { handle(row) { return row; } }
};
module.exports.formatSku = function helper(row) { return row.sku; };
