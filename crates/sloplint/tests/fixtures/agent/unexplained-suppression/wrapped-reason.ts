/* eslint-disable no-alert,
   no-console --
   eslint
   cannot see the host globals */
alert("ready");
console.log("ready");

/* eslint-disable no-alert,
   no-console --
   eslint "no-console": the CLI owns console output */
alert("done");
console.log("done");

/* eslint v8
   cannot see the host globals */
// @ts-ignore
const versioned: string = 1;

/* eslint crashes -- generated bindings confuse its parser */
// @ts-ignore
const dashed: string = 1;

// eslint crashes
// @ts-ignore
const shortReason: string = 1;

// eslint-disable-next-line no-undef -- eslint expected: "off" actual: "error" -- the browser injects this global
alert("global");

// eslint-disable-next-line no-undef -- eslint v9.0: error -- the browser injects this global
alert("versionedGlobal");

// eslint-disable-next-line no-undef -- eslint "window is not defined": error -- the browser injects this global
alert("quotedDiagnostic");

/** eslint v9.0: error -- the browser injects this global */
// @ts-ignore
const jsdocVersioned: string = 1;

/**
 * eslint v9.0: error --
 *   the browser injects this global
 */
// @ts-ignore
const jsdocWrapped: string = 1;
