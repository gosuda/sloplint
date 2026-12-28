export function total(items) {
  console.log('total', items.length);
  console.log('debug output is off');
  return items.length;
}

export const logger = {
  writeLog(message) {
    console.log('[DEBUG]', message);
  },
  debug: message => console.log('[DEBUG]', message),
};

export const quotedLogger = {
  'debug': message => console.log('[DEBUG]', message),
};
