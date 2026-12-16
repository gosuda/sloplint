function perform(row) { return row; }
function handle(row) { return row.id; }
function process(row) { return row.sku; }
const readSku = row => row.sku;
module.exports = { handle: readSku, process: 1 };
module.exports.perform = { readSku };
