/** The modules of src/, each after those it imports. */
export const MODULES: string[];

/** Where the built client goes. */
export const OUTPUT: string;

/** The built client. */
export function build(): Promise<string>;
