/** The modules of src/, each after those it imports. */
export const MODULES: string[];

/** Where the built client goes. */
export const OUTPUT: string;

/** The built client. */
export function build(): Promise<string>;

/** The modules of src/ of the development aids (#184), each after those it imports. */
export const DEBUG_MODULES: string[];

/** Where the built development aids go. */
export const DEBUG_OUTPUT: string;

/** The built development aids. */
export function buildDebug(): Promise<string>;
