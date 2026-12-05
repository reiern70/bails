/**
 * The widgets: each its module, src/widgets/<widget>.ts, the style sheets of @antilia/core it takes, and those of its
 * own, from styles/, after them; a widget the server draws alone, as the wizard, has no module (script: false).
 */
export const WIDGETS: Array<{ name: string; styles: string[]; own?: string[]; script?: false }>;

/** Where the files go. */
export const ASSETS: string;

/** Where their table goes. */
export const TABLE: string;

/** The folder of @antilia/core's modules, which `@antilia/core/<module>` names. */
export const CORE_MODULES: string;

/** The version of @antilia/core the build takes. */
export const CORE: string;

/** The built files, by their names in assets/, and the table, under 'assets.rs'. */
export function build(): Promise<Map<string, string>>;

/** Writes the built files. */
export function write(files: Map<string, string>): Promise<void>;
