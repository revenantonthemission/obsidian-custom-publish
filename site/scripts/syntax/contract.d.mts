export type SyntaxKind = 'core' | 'setting' | 'policy' | 'site' | 'plugin';
export type SyntaxStatus = 'same' | 'gap';
export type SyntaxGround = 'seen' | 'stated' | 'port' | 'report' | 'known' | 'own';

/** A check on a JSON file the preprocessor wrote: the array at `field`. */
export interface JsonCheck {
  readonly file: string;
  readonly field: string;
  readonly includes?: readonly string[];
  readonly excludes?: readonly string[];
}

export interface SyntaxRow {
  /** The note's file name without `.md`. */
  readonly id: string;
  readonly family: string;
  readonly name: string;
  readonly kind: SyntaxKind;
  readonly status: SyntaxStatus;
  /** Gap rows only: what the site does instead. Markdown. */
  readonly today?: string;
  /**
   * Where the expectation comes from when Obsidian's help does not state it.
   * Not a check: it tells a reader which rows to look at in the app first.
   */
  readonly restsOn?: readonly SyntaxGround[];
  /** Why the judge leaves the row out. Such a row has no note and no checks. */
  readonly unjudged?: string;
  readonly html?: readonly RegExp[];
  readonly noHtml?: readonly RegExp[];
  readonly text?: readonly RegExp[];
  readonly noText?: readonly RegExp[];
  readonly hides?: boolean;
  readonly json?: readonly JsonCheck[];
  readonly warns?: readonly RegExp[];
  /**
   * The note makes the build stop: patterns the stderr of that run must
   * match. A row with `stops` carries no other check.
   */
  readonly stops?: readonly RegExp[];
  /** Patterns the note's own text must match. Not a check of the output. */
  readonly source?: readonly RegExp[];
}

export interface GeneratedNote {
  readonly name: string;
  readonly body: string;
}

export const KINDS: Readonly<Record<SyntaxKind, string>>;
export const GROUNDS: Readonly<Record<SyntaxGround, string>>;
export const UNCOUNTED_GAPS: Readonly<Record<string, string>>;
export const SUPPORT_NOTES: readonly string[];
export const GENERATED_NOTES: readonly GeneratedNote[];
export const rows: readonly SyntaxRow[];
export function hiddenMarker(id: string): string;
