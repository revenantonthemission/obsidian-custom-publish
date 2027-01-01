import type { RedirectRule } from '../redirect-table.mjs';

/** One checked row of site/config/retired-addresses.json. */
export interface RetiredAddress {
  readonly from: string;
  readonly to: string;
  readonly tag: string;
}

export interface ResolvedRetiredAddresses {
  /** Rows that hold for this build. */
  readonly kept: readonly RetiredAddress[];
  /** Their rules: one per row, two where the old address has a decomposed (NFD) form. */
  readonly rules: readonly RedirectRule[];
  /** Rows whose old address has a page again. */
  readonly taken: readonly RetiredAddress[];
  /** Rows whose tag has no page in this build. */
  readonly orphaned: readonly RetiredAddress[];
}

/** Throws RETIRED_ADDRESS_INVALID on a badly written list. */
export function parseRetiredAddresses(value: unknown): readonly RetiredAddress[];
/** `listFile` is a test seam: it defaults to the committed list. */
export function readRetiredAddresses(listFile?: string | URL): Promise<readonly RetiredAddress[]>;
export function resolveRetiredAddresses(
  outDir: string,
  rows: readonly RetiredAddress[]
): Promise<ResolvedRetiredAddresses>;
export function describeRetiredAddresses(resolved: ResolvedRetiredAddresses): string;
