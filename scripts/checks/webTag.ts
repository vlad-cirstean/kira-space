/** The tag of a test only a browser can run. The GPUI config leaves exactly these out and the spec
 * lock counts exactly these. No imports: Playwright loads this with the config. */
export const WEB_TAG = /@web(?![\w/-])/;

/** The tag of a test of what only the desktop app does. The web projects leave it out. */
export const DESKTOP_TAG = /@desktop(?![\w/-])/;
