/**
 * @param {string} host
 * @param {string} user
 * @param {string} path
 */
export default (host, user, path) => user + "@" + host + ":" + path;
