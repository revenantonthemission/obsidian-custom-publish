import type { AstroIntegration } from 'astro';
import type { RedirectRule } from '../redirect-table.mjs';
import type { RetiredAddress } from './retired-addresses.mjs';

export interface RedirectTable {
  readonly version: 1;
  readonly rules: readonly RedirectRule[];
}

export interface WriteRedirectTableOptions {
  /** Rows of site/config/retired-addresses.json; none when left out. */
  readonly retired?: readonly RetiredAddress[];
  /** Receives one line that counts the retired addresses kept and dropped. */
  readonly log?: (line: string) => void;
}

/**
 * Writes `<outDir>/_redirects.json` from the built tag pages and the retired
 * addresses that apply to this build. Rejects with a
 * coded error (REDIRECT_TARGET_MISSING, REDIRECT_PATH_INVALID, ...) and writes
 * no table when the rules cannot be proven.
 */
export function writeRedirectTable(
  outDir: string | URL,
  options?: WriteRedirectTableOptions
): Promise<RedirectTable>;

/** `listFile` is a test seam: it defaults to the committed list. */
export default function legacyRedirectsIntegration(options?: {
  readonly listFile?: string | URL;
}): AstroIntegration;
