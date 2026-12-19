function perform(row) { return row.total; }
const handle = row => row.id;
function process(row) { return row.sku; }
module.exports = { process, handle: handle };
module.exports.perform = (perform);
