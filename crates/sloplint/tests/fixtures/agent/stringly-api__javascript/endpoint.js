/**
 * @param {string} scheme
 * @param {string} host
 * @param {string} path
 * @returns {string}
 */
export function formatEndpoint(scheme, host, path) {
  return scheme.trim() + "://" + host.trim() + "/" + path.trim();
}
