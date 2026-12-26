/* eslint no-console : "off" */
// @ts-ignore
const one: string = 1;

/* eslint
   no-console: "off" */
// @ts-ignore
const two: string = 2;

/* eslint "no-console": "off" */
// @ts-ignore
const three: string = 3;

/* eslint no-console: "off" -- settings are documented */
// @ts-ignore
const four: string = 4;

/* eslint no-console: 0 no-alert: 0 */
// @ts-ignore
const five: string = 5;

/* eslint local/no.foo: "off" */
// @ts-ignore
const six: string = 6;

/* eslint { "no-console": 0 } */
// @ts-ignore
const seven: string = 7;

/* eslint "local/my rule": "off" */
// @ts-ignore
const eight: string = 8;

/* eslint no-console: ["WARN"] */
// @ts-ignore
const nine: string = 9;

/* eslint v2: off */
// @ts-ignore
const ten: string = 10;

/* eslint no-console: 0.0 */
// @ts-ignore
const eleven: string = 11;

// eslint-disable-next-line no-console -- eslint no-console: off
console.log("twelve");

/* eslint-disable no-console --
   eslint no-console: "off" */
console.log("thirteen");

/* eslint-disable no-console -- eslint
   no-console: off */
console.log("fourteen");

/** eslint no-console: "off" */
// @ts-ignore
const fifteen: string = 15;
