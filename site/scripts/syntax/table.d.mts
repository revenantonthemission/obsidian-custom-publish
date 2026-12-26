import type { SyntaxRow } from './contract.mjs';

/** Absolute path of docs/authoring/obsidian-syntax.md. */
export const DOCUMENT: string;
export const TABLE_START: string;
export const TABLE_END: string;

/** The text between the two markers, without them. */
export function renderTable(allRows?: readonly SyntaxRow[]): string;
/** The table a document holds now, or null when the markers are missing. */
export function tableIn(documentText: string): string | null;
/** The document with its table replaced. Throws when the markers are missing. */
export function withTable(documentText: string, table: string): string;
