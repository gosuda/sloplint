export default { process(row) { return row.total; } };
export const handle = (row => row.id, 42);
