// C-02 and C-03 (accessibility-checklist.md): contrast of the HIG token layer,
// recomputed from site/src/styles/tokens.css on every run so a token edit that
// breaks a pair fails here, before any browser check. Includes the mockups
// review fixes R-01 (code panel) and R-02 (non-text on the regular glass bar).
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, test } from 'vitest';

const SITE_ROOT = resolve(import.meta.dirname, '..', '..');
const TOKENS_PATH = resolve(SITE_ROOT, 'src', 'styles', 'tokens.css');
const THEME_PATHS = {
  light: resolve(SITE_ROOT, 'src', 'lib', 'shiki-themes', 'xcode-light.json'),
  dark: resolve(SITE_ROOT, 'src', 'lib', 'shiki-themes', 'xcode-dark.json'),
} as const;

type Scheme = 'light' | 'dark';
type Rgba = readonly [number, number, number, number];

const TEXT_MIN = 4.5;
const NON_TEXT_MIN = 3;
const HUES = ['blue', 'green', 'orange', 'red', 'purple', 'gray'] as const;
const HL_CLASSES = [
  'hl-red',
  'hl-orange',
  'hl-yellow',
  'hl-green',
  'hl-blue',
  'hl-purple',
] as const;
const HL_FILL_TOKENS = [
  '--c-hl-red',
  '--c-hl-orange',
  '--c-hl-yellow',
  '--c-hl-green',
  '--c-hl-blue',
  '--c-hl-purple',
] as const;
const HL_LIGHT_VALUES: Record<(typeof HL_FILL_TOKENS)[number], string> = {
  '--c-hl-red': 'rgba(255, 59, 48, 0.2)',
  '--c-hl-orange': 'rgba(255, 149, 0, 0.2)',
  '--c-hl-yellow': 'rgba(255, 204, 0, 0.2)',
  '--c-hl-green': 'rgba(52, 199, 89, 0.2)',
  '--c-hl-blue': 'rgba(0, 122, 255, 0.2)',
  '--c-hl-purple': 'rgba(175, 82, 222, 0.2)',
};
const HL_DARK_VALUES: Record<(typeof HL_FILL_TOKENS)[number], string> = {
  '--c-hl-red': 'rgba(255, 69, 58, 0.24)',
  '--c-hl-orange': 'rgba(255, 159, 10, 0.24)',
  '--c-hl-yellow': 'rgba(255, 214, 10, 0.24)',
  '--c-hl-green': 'rgba(48, 209, 88, 0.24)',
  '--c-hl-blue': 'rgba(10, 132, 255, 0.24)',
  '--c-hl-purple': 'rgba(191, 90, 242, 0.24)',
};

/** Every color token design-system-mapping.md defines, plus the review fixes. */
const COLOR_TOKENS = [
  '--c-bg',
  '--c-bg-grouped',
  '--c-surface',
  '--c-surface-2',
  '--c-code-bg',
  '--c-text',
  '--c-text-secondary',
  '--c-text-tertiary',
  '--c-separator',
  '--c-control-border',
  '--c-fill',
  '--c-tint',
  '--c-tint-hover',
  '--c-tint-fill',
  '--c-on-tint',
  '--c-scrim',
  '--c-glass-regular',
  '--c-glass-thick',
  '--c-bar-focus-ring',
  '--c-bar-indicator',
  // Loop-back 1 state colors (NFR1; review findings R-05 and R-12).
  '--c-segment-indicator',
  '--c-selected-secondary-text',
  '--c-code-highlight',
  '--c-mark-fill',
  ...HL_FILL_TOKENS,
  ...HUES.flatMap((hue) => [`--c-${hue}`, `--c-${hue}-text`]),
] as const;

/** Non-color tokens: type, spacing, radius, elevation, layout and motion. */
const SCALE_TOKENS = [
  '--glass-blur',
  '--c-glass-edge',
  '--shadow-float',
  '--c-callout-mix',
  '--font-body',
  '--font-code',
  '--text-large-title',
  '--text-title-1',
  '--text-title-2',
  '--text-title-3',
  '--text-headline',
  '--text-body',
  '--text-callout',
  '--text-subheadline',
  '--text-footnote',
  '--text-caption',
  '--space-1',
  '--space-2',
  '--space-3',
  '--space-4',
  '--space-5',
  '--space-6',
  '--space-8',
  '--space-10',
  '--space-12',
  '--space-16',
  '--radius-xs',
  '--radius-sm',
  '--radius-md',
  '--radius-lg',
  '--radius-capsule',
  '--max-reading',
  '--outline-width',
  '--dur-fast',
  '--dur-normal',
  '--dur-slow',
  '--ease-standard',
  '--ease-spring',
] as const;

// A formatter may print an attribute selector with either quote, so a `"` in
// the opener matches `"` or `'`.
function findOpener(css: string, opener: string): number {
  const pattern = opener.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/"/g, `["']`);
  return css.search(new RegExp(pattern));
}

function readBlock(css: string, opener: string): string {
  const start = findOpener(css, opener);
  if (start === -1) throw new Error(`tokens.css has no block opened by ${opener}`);
  let depth = 0;
  for (let index = css.indexOf('{', start); index < css.length; index += 1) {
    if (css[index] === '{') depth += 1;
    if (css[index] === '}') {
      depth -= 1;
      if (depth === 0) return css.slice(css.indexOf('{', start) + 1, index);
    }
  }
  throw new Error(`tokens.css block ${opener} is not closed`);
}

function declarations(block: string): Map<string, string> {
  const map = new Map<string, string>();
  const withoutComments = block.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const match of withoutComments.matchAll(/(--[a-z0-9-]+|[a-z][a-z0-9-]*)\s*:\s*([^;]+);/g)) {
    map.set(match[1]!, match[2]!.trim().replace(/\s+/g, ' '));
  }
  return map;
}

function loadTokens(): {
  light: Map<string, string>;
  dark: Map<string, string>;
  darkByAttribute: Map<string, string>;
} {
  const css = readFileSync(TOKENS_PATH, 'utf8');
  const light = declarations(readBlock(css, ':root {'));
  const mediaBlock = readBlock(css, '@media (prefers-color-scheme: dark)');
  const darkBySystem = declarations(readBlock(mediaBlock, ':root:not([data-theme="light"]) {'));
  const darkByAttribute = declarations(readBlock(css, ':root[data-theme="dark"] {'));
  return {
    light,
    dark: new Map([...light, ...darkBySystem]),
    darkByAttribute: new Map([...light, ...darkByAttribute]),
  };
}

function resolveValue(tokens: Map<string, string>, name: string, seen = new Set<string>()): string {
  const value = tokens.get(name);
  if (value === undefined) throw new Error(`${name} is not defined`);
  const reference = /^var\((--[a-z0-9-]+)\)$/.exec(value);
  if (reference === null) return value;
  if (seen.has(name)) throw new Error(`${name} refers to itself`);
  return resolveValue(tokens, reference[1]!, new Set([...seen, name]));
}

function parseColor(value: string): Rgba {
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value);
  if (hex !== null) {
    const digits = hex[1]!.length === 3 ? [...hex[1]!].map((d) => d + d).join('') : hex[1]!;
    return [0, 2, 4]
      .map((offset) => parseInt(digits.slice(offset, offset + 2), 16))
      .concat(1) as unknown as Rgba;
  }
  const rgba = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([\d.]+)\s*)?\)$/.exec(value);
  if (rgba !== null) {
    return [
      Number(rgba[1]),
      Number(rgba[2]),
      Number(rgba[3]),
      rgba[4] === undefined ? 1 : Number(rgba[4]),
    ];
  }
  throw new Error(`"${value}" is not a hex or rgba() color`);
}

function color(tokens: Map<string, string>, name: string): Rgba {
  return parseColor(resolveValue(tokens, name));
}

/** Source-over compositing in sRGB, the method the design's evidence used. */
function composite(top: Rgba, backdrop: Rgba): Rgba {
  const alpha = top[3];
  return [0, 1, 2]
    .map((channel) => top[channel]! * alpha + backdrop[channel]! * (1 - alpha))
    .concat(1) as unknown as Rgba;
}

function luminance([r, g, b]: Rgba): number {
  const linear = (channel: number): number => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
}

function contrast(foreground: Rgba, background: Rgba): number {
  const opaque = foreground[3] < 1 ? composite(foreground, background) : foreground;
  const [lighter, darker] = [luminance(opaque), luminance(background)].sort((a, b) => b - a);
  return (lighter! + 0.05) / (darker! + 0.05);
}

function failures(pairs: readonly { label: string; ratio: number; minimum: number }[]): string[] {
  return pairs
    .filter(({ ratio, minimum }) => ratio < minimum)
    .map(({ label, ratio, minimum }) => `${label}: ${ratio.toFixed(2)} < ${minimum}`);
}

const SCHEMES: readonly Scheme[] = ['light', 'dark'];
const BLACK: Rgba = [0, 0, 0, 1];
const WHITE: Rgba = [255, 255, 255, 1];
/** The backdrop that scrolls under glass can be anything; the worst case is the opposite extreme. */
const WORST_BACKDROP: Record<Scheme, Rgba> = { light: BLACK, dark: WHITE };

describe('HIG token layer (tokens.css)', () => {
  const tokens = loadTokens();
  const byScheme: Record<Scheme, Map<string, string>> = { light: tokens.light, dark: tokens.dark };

  test('defines every design-system token, and both dark blocks agree', () => {
    const missing = [...COLOR_TOKENS, ...SCALE_TOKENS].filter((name) => !tokens.light.has(name));
    expect(missing).toEqual([]);
    for (const name of COLOR_TOKENS) {
      expect(() => color(tokens.dark, name), name).not.toThrow();
      expect(
        resolveValue(tokens.darkByAttribute, name),
        `${name} differs between the two dark blocks`
      ).toBe(resolveValue(tokens.dark, name));
    }
  });

  test('opaque text pairs reach 4.5:1 in both appearances (C-02)', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const grounds = ['--c-bg', '--c-bg-grouped', '--c-surface', '--c-surface-2'];
      const texts = ['--c-text', '--c-text-secondary', '--c-tint', '--c-tint-hover'];
      return [
        ...texts.flatMap((text) =>
          grounds.map((ground) => ({
            label: `${scheme} ${text} on ${ground}`,
            ratio: contrast(color(map, text), color(map, ground)),
            minimum: TEXT_MIN,
          }))
        ),
        {
          label: `${scheme} --c-on-tint on --c-tint-fill`,
          ratio: contrast(color(map, '--c-on-tint'), color(map, '--c-tint-fill')),
          minimum: TEXT_MIN,
        },
      ];
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('control boundaries and the focus ring reach 3:1 against every ground (C-02)', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      return ['--c-bg', '--c-bg-grouped', '--c-surface', '--c-surface-2'].flatMap((ground) =>
        ['--c-control-border', '--c-tint'].map((token) => ({
          label: `${scheme} ${token} against ${ground}`,
          ratio: contrast(color(map, token), color(map, ground)),
          minimum: NON_TEXT_MIN,
        }))
      );
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('callout titles reach 4.5:1 on their tinted fill and graph nodes 3:1 on the page', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const mix = Number.parseFloat(resolveValue(map, '--c-callout-mix')) / 100;
      return HUES.flatMap((hue) => {
        const base = color(map, `--c-${hue}`);
        const text = color(map, `--c-${hue}-text`);
        const page = color(map, '--c-bg');
        const fill = composite([base[0], base[1], base[2], mix], page);
        // Light graph nodes use the text variant, dark ones the base (design-system-mapping.md).
        const node = scheme === 'light' ? text : base;
        return [
          {
            label: `${scheme} ${hue} callout title on fill`,
            ratio: contrast(text, fill),
            minimum: TEXT_MIN,
          },
          {
            label: `${scheme} ${hue} graph node on page`,
            ratio: contrast(node, page),
            minimum: NON_TEXT_MIN,
          },
        ];
      });
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('graph category tokens are the text variant in light and the base color in dark, at 3:1 on the page', () => {
    const categories = {
      os: 'blue',
      web: 'green',
      db: 'orange',
      network: 'purple',
      hub: 'red',
      etc: 'gray',
    } as const;
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      return Object.entries(categories).map(([category, hue]) => {
        const token = `--c-graph-${category}`;
        const expected = scheme === 'light' ? `--c-${hue}-text` : `--c-${hue}`;
        expect(resolveValue(map, token), `${scheme} ${token}`).toBe(resolveValue(map, expected));
        if (scheme === 'dark') {
          expect(
            resolveValue(tokens.darkByAttribute, token),
            `${token} differs between the two dark blocks`
          ).toBe(resolveValue(tokens.dark, token));
        }
        return {
          label: `${scheme} ${token} on --c-bg`,
          ratio: contrast(color(map, token), color(map, '--c-bg')),
          minimum: NON_TEXT_MIN,
        };
      });
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('regular glass carries primary text at 4.5:1 over the worst-case backdrop (C-03)', () => {
    const pairs = SCHEMES.map((scheme) => {
      const map = byScheme[scheme];
      const surface = composite(color(map, '--c-glass-regular'), WORST_BACKDROP[scheme]);
      return {
        label: `${scheme} --c-text on regular glass`,
        ratio: contrast(color(map, '--c-text'), surface),
        minimum: TEXT_MIN,
      };
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('thick glass carries every text token at 4.5:1 over the worst-case backdrop (C-03)', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const surface = composite(color(map, '--c-glass-thick'), WORST_BACKDROP[scheme]);
      return ['--c-text', '--c-text-secondary', '--c-tint'].map((text) => ({
        label: `${scheme} ${text} on thick glass`,
        ratio: contrast(color(map, text), surface),
        minimum: TEXT_MIN,
      }));
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('the focus ring and current-item indicator on the regular glass bar reach 3:1 (R-02)', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const surface = composite(color(map, '--c-glass-regular'), WORST_BACKDROP[scheme]);
      return ['--c-bar-focus-ring', '--c-bar-indicator'].map((token) => ({
        label: `${scheme} ${token} on regular glass`,
        ratio: contrast(color(map, token), surface),
        minimum: NON_TEXT_MIN,
      }));
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('every Xcode-style syntax color reaches 4.5:1 on the code panel token (R-01)', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const theme = JSON.parse(readFileSync(THEME_PATHS[scheme], 'utf8')) as {
        type: string;
        colors: Record<string, string>;
        tokenColors: { scope?: string | string[]; settings: { foreground?: string } }[];
      };
      expect(theme.type).toBe(scheme);
      const panel = color(byScheme[scheme], '--c-code-bg');
      expect(parseColor(theme.colors['editor.background']!.toLowerCase())).toEqual(panel);
      const foregrounds = [
        { label: 'editor.foreground', value: theme.colors['editor.foreground']! },
        ...theme.tokenColors.flatMap((rule) =>
          rule.settings.foreground === undefined
            ? []
            : [{ label: String(rule.scope), value: rule.settings.foreground }]
        ),
      ];
      expect(foregrounds.length).toBeGreaterThan(10);
      return foregrounds.map(({ label, value }) => ({
        label: `${scheme} ${label}`,
        ratio: contrast(parseColor(value.toLowerCase()), panel),
        minimum: TEXT_MIN,
      }));
    });
    expect(failures(pairs)).toEqual([]);
  });
});

/** The Xcode-style syntax colors of one appearance (src/lib/shiki-themes). */
function syntaxColors(scheme: Scheme): { label: string; value: Rgba }[] {
  const theme = JSON.parse(readFileSync(THEME_PATHS[scheme], 'utf8')) as {
    colors: Record<string, string>;
    tokenColors: { scope?: string | string[]; settings: { foreground?: string } }[];
  };
  return [
    { label: 'editor.foreground', value: theme.colors['editor.foreground']! },
    ...theme.tokenColors.flatMap((rule) =>
      rule.settings.foreground === undefined
        ? []
        : [{ label: String(rule.scope), value: rule.settings.foreground }]
    ),
  ].map(({ label, value }) => ({ label, value: parseColor(value.toLowerCase()) }));
}

// Loop-back 1 (NFR1; Build and Test targets NFR1-b and NFR1-c; review findings
// R-05 and R-12): state colors the first token set did not compute.
describe('selection and highlight states (NFR1; R-05, R-12)', () => {
  const tokens = loadTokens();
  const byScheme: Record<Scheme, Map<string, string>> = { light: tokens.light, dark: tokens.dark };

  test("the selected segment's indicator reaches 3:1 against its track on every ground (R-05)", () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const grounds: Record<string, Rgba> = {
        '--c-bg': color(map, '--c-bg'),
        '--c-bg-grouped': color(map, '--c-bg-grouped'),
        'worst-case thick glass': composite(color(map, '--c-glass-thick'), WORST_BACKDROP[scheme]),
      };
      return Object.entries(grounds).map(([ground, rgba]) => ({
        label: `${scheme} --c-segment-indicator against the --c-fill track on ${ground}`,
        ratio: contrast(
          color(map, '--c-segment-indicator'),
          composite(color(map, '--c-fill'), rgba)
        ),
        minimum: NON_TEXT_MIN,
      }));
    });
    expect(failures(pairs)).toEqual([]);
  });

  test("the selected search option's secondary line reaches 4.5:1 on its fill over thick glass, with and without the scrim (R-12)", () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const backdrops: Record<string, Rgba> = {
        'no scrim': WORST_BACKDROP[scheme],
        scrim: composite(color(map, '--c-scrim'), WORST_BACKDROP[scheme]),
      };
      return Object.entries(backdrops).map(([backdrop, rgba]) => {
        const glass = composite(color(map, '--c-glass-thick'), rgba);
        return {
          label: `${scheme} --c-selected-secondary-text on --c-fill over thick glass, ${backdrop}`,
          ratio: contrast(
            color(map, '--c-selected-secondary-text'),
            composite(color(map, '--c-fill'), glass)
          ),
          minimum: TEXT_MIN,
        };
      });
    });
    expect(failures(pairs)).toEqual([]);
  });

  test('every Xcode-style syntax color reaches 4.5:1 on a highlighted code line (R-12)', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const line = composite(color(map, '--c-code-highlight'), color(map, '--c-code-bg'));
      return syntaxColors(scheme).map(({ label, value }) => ({
        label: `${scheme} ${label} on --c-code-highlight`,
        ratio: contrast(value, line),
        minimum: TEXT_MIN,
      }));
    });
    expect(failures(pairs)).toEqual([]);
  });

  // Loop-back 2 (NFR1-b; review finding R-17): a highlight sits on more than
  // the page ground. The link color is read from the stylesheets, so the pair
  // checked is the pair the site paints.
  test('a link inside a highlight reaches 4.5:1 on --c-mark-fill over every ground it can sit on (R-12, R-17)', () => {
    const link = highlightLinkTokens();
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const page = color(map, '--c-bg');
      const mix = Number.parseFloat(resolveValue(map, '--c-callout-mix')) / 100;
      const grounds: Record<string, Rgba> = {
        '--c-bg': page,
        '--c-bg-grouped (homepage note outside a card)': color(map, '--c-bg-grouped'),
        '--c-surface (homepage card)': color(map, '--c-surface'),
        '--c-surface-2 (table header)': color(map, '--c-surface-2'),
        ...Object.fromEntries(
          HUES.map((hue) => {
            const base = color(map, `--c-${hue}`);
            return [`${hue} callout`, composite([base[0], base[1], base[2], mix], page)];
          })
        ),
      };
      return Object.entries(grounds).flatMap(([ground, rgba]) => {
        const mark = composite(color(map, '--c-mark-fill'), rgba);
        return [
          { role: 'link', token: link.rest },
          { role: 'hovered link', token: link.hover },
          { role: 'text', token: '--c-text' },
        ].map(({ role, token }) => ({
          label: `${scheme} ${role} (${token}) on --c-mark-fill over ${ground}`,
          ratio: contrast(color(map, token), mark),
          minimum: TEXT_MIN,
        }));
      });
    });
    expect(failures(pairs)).toEqual([]);
  });
});

const STYLES_DIR = resolve(SITE_ROOT, 'src', 'styles');

/** Every `selector { declarations }` pair of a stylesheet, nested at-rules included. */
function rules(css: string): { selectors: string[]; body: string }[] {
  const withoutComments = css.replace(/\/\*[\s\S]*?\*\//g, '');
  return [...withoutComments.matchAll(/([^{};]+)\{([^{}]*)\}/g)].map((match) => ({
    selectors: match[1]!.split(',').map((selector) => selector.trim().replace(/\s+/g, ' ')),
    body: match[2]!,
  }));
}

/** The token the last rule matching `pattern` sets `color` to, across the given sheets. */
function colorTokenFor(sheets: readonly string[], pattern: RegExp): string | undefined {
  let found: string | undefined;
  for (const css of sheets) {
    for (const { selectors, body } of rules(css)) {
      if (!selectors.some((selector) => pattern.test(selector))) continue;
      const value = /(?:^|;)\s*color:\s*var\((--[a-z0-9-]+)\)/.exec(body);
      if (value !== null) found = value[1];
    }
  }
  return found;
}

/**
 * The tokens a link inside `mark` is painted with, at rest and on hover: the
 * site's highlight rule when one sets them, otherwise the plain link colors
 * of base.css.
 */
function highlightLinkTokens(): { rest: string; hover: string } {
  const base = [readFileSync(resolve(STYLES_DIR, 'base.css'), 'utf8')];
  const sheets = readdirSync(STYLES_DIR)
    .filter((name) => name.endsWith('.css'))
    .map((name) => readFileSync(resolve(STYLES_DIR, name), 'utf8'));
  const markRest = colorTokenFor(sheets, /\bmark a$/);
  const markHover = colorTokenFor(sheets, /\bmark a:hover$/);
  const rest = markRest ?? colorTokenFor(base, /^a$/);
  // A highlight rule (`.post-content mark a`, class specificity) outranks
  // base.css's `a:hover`, so its color also holds on hover unless a
  // highlight hover rule sets another.
  const hover = markHover ?? markRest ?? colorTokenFor(base, /^a:hover$/);
  if (rest === undefined || hover === undefined) {
    throw new Error('no stylesheet sets the color of a link inside a highlight');
  }
  return { rest, hover };
}

const HIGHLIGHT_PATH = resolve(STYLES_DIR, 'highlight.css');
const CONTENT_ROOT = resolve(SITE_ROOT, '..', 'content');
const BASE_HIGHLIGHT_SELECTORS = [
  '.post-content mark',
  '.post-content mark a',
  '.post-content mark a:hover',
] as const;
const EXPECTED_ADDED_SELECTORS = [
  '.site-page-content mark',
  '.site-page-content mark a',
  '.site-page-content mark a:hover',
  ...HL_CLASSES.flatMap((name) => [
    `.post-content mark.${name}`,
    `.site-page-content mark.${name}`,
  ]),
] as const;

function highlightRules(): { selectors: string[]; body: string }[] {
  return rules(readFileSync(HIGHLIGHT_PATH, 'utf8'));
}

function ruleFor(
  css: string,
  selector: string
): { body: string; declarations: Map<string, string> } {
  const matches = rules(css).filter(
    (rule) => rule.selectors.length === 1 && rule.selectors[0] === selector
  );
  if (matches.length !== 1) {
    throw new Error(`expected one rule for ${selector}, found ${matches.length}`);
  }
  return { body: matches[0]!.body, declarations: declarations(matches[0]!.body) };
}

function highlightGrounds(tokens: Map<string, string>): Record<string, Rgba> {
  const page = color(tokens, '--c-bg');
  const mix = Number.parseFloat(resolveValue(tokens, '--c-callout-mix')) / 100;
  return {
    '--c-bg': page,
    '--c-bg-grouped': color(tokens, '--c-bg-grouped'),
    '--c-surface': color(tokens, '--c-surface'),
    '--c-surface-2': color(tokens, '--c-surface-2'),
    ...Object.fromEntries(
      HUES.map((hue) => {
        const base = color(tokens, `--c-${hue}`);
        return [`${hue} callout`, composite([base[0], base[1], base[2], mix], page)];
      })
    ),
  };
}

function markdownFiles(dir: string): string[] {
  if (!existsSync(dir)) throw new Error(`${dir} does not exist`);
  const files: string[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = resolve(dir, entry.name);
    if (entry.isDirectory()) files.push(...markdownFiles(path));
    else if (entry.isFile() && entry.name.endsWith('.md')) files.push(path);
  }
  return files;
}

describe('highlight fill tokens and rules (BR6.1–BR6.8)', () => {
  const tokens = loadTokens();
  const byScheme: Record<Scheme, Map<string, string>> = { light: tokens.light, dark: tokens.dark };
  const highlightCss = readFileSync(HIGHLIGHT_PATH, 'utf8');

  test('defines the six highlight fill tokens in every theme block, with matching dark blocks', () => {
    for (const token of HL_FILL_TOKENS) {
      expect(tokens.light.has(token), token).toBe(true);
      expect(resolveValue(tokens.dark, token), token).toBe(
        resolveValue(tokens.darkByAttribute, token)
      );
    }
  });

  test('every highlight fill is a pinned rgba literal in all three theme blocks', () => {
    for (const token of HL_FILL_TOKENS) {
      expect(tokens.light.get(token), token).toBe(HL_LIGHT_VALUES[token]);
      expect(resolveValue(tokens.dark, token), token).toBe(HL_DARK_VALUES[token]);
      expect(resolveValue(tokens.darkByAttribute, token), token).toBe(HL_DARK_VALUES[token]);
      for (const value of [
        tokens.light.get(token),
        resolveValue(tokens.dark, token),
        resolveValue(tokens.darkByAttribute, token),
      ]) {
        expect(value, token).toMatch(/^rgba?\(\s*\d+\s*,\s*\d+\s*,\s*\d+\s*,\s*[\d.]+\s*\)$/);
        expect(value, token).not.toMatch(/calc\(|env\(|color-mix\(/);
      }
    }
  });

  test('every highlight fill carries body text at 4.5:1 over all ten grounds in both themes', () => {
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const grounds = highlightGrounds(map);
      return HL_FILL_TOKENS.flatMap((fill) =>
        Object.entries(grounds).map(([ground, rgba]) => ({
          label: `${scheme} --c-text on ${fill} over ${ground}`,
          ratio: contrast(color(map, '--c-text'), composite(color(map, fill), rgba)),
          minimum: TEXT_MIN,
        }))
      );
    });
    expect(pairs).toHaveLength(120);
    expect(failures(pairs)).toEqual([]);
  });

  test('every highlight fill carries the rule-layer link color at 4.5:1 over all ten grounds in both themes', () => {
    const link = highlightLinkTokens();
    expect(link.rest).toBe('--c-tint-hover');
    const pairs = SCHEMES.flatMap((scheme) => {
      const map = byScheme[scheme];
      const grounds = highlightGrounds(map);
      return HL_FILL_TOKENS.flatMap((fill) =>
        Object.entries(grounds).map(([ground, rgba]) => ({
          label: `${scheme} ${link.rest} on ${fill} over ${ground}`,
          ratio: contrast(color(map, link.rest), composite(color(map, fill), rgba)),
          minimum: TEXT_MIN,
        }))
      );
    });
    expect(pairs).toHaveLength(120);
    expect(failures(pairs)).toEqual([]);
  });

  test('maps every highlight class one-to-one to exactly one fill token in both containers', () => {
    const classTokens = new Map<string, string>();
    for (const name of HL_CLASSES) {
      const token = `--c-hl-${name.slice(3)}`;
      classTokens.set(name, token);
      for (const container of ['post-content', 'site-page-content']) {
        const rule = ruleFor(highlightCss, `.${container} mark.${name}`);
        expect(Array.from(rule.declarations.entries()), `${container} ${name}`).toEqual([
          ['background-color', `var(${token})`],
        ]);
      }
    }
    expect(classTokens.size).toBe(HL_CLASSES.length);
    for (const token of HL_FILL_TOKENS) {
      expect([...classTokens.entries()].filter(([, value]) => value === token)).toHaveLength(1);
    }
  });

  test('mirrors the post rules onto the site page and scopes every selector to a reading container', () => {
    const parsed = highlightRules();
    expect(parsed).toHaveLength(18);
    for (const rule of parsed) {
      expect(rule.selectors).toHaveLength(1);
      expect(rule.selectors[0]).toMatch(/^\.(post-content|site-page-content)\b/);
    }
    for (const [post, site] of [
      ['.post-content mark', '.site-page-content mark'],
      ['.post-content mark a', '.site-page-content mark a'],
      ['.post-content mark a:hover', '.site-page-content mark a:hover'],
    ]) {
      const postRule = ruleFor(highlightCss, post);
      const siteRule = ruleFor(highlightCss, site);
      expect(Array.from(siteRule.declarations.entries()), site).toEqual(
        Array.from(postRule.declarations.entries())
      );
    }
  });

  test('keeps the post-surface default mark, link and hover rules unchanged', () => {
    expect(Array.from(ruleFor(highlightCss, '.post-content mark').declarations.entries())).toEqual([
      ['padding', '0.1em 0.2em'],
      ['border-radius', '2px'],
      ['background', 'var(--c-mark-fill)'],
      ['color', 'inherit'],
    ]);
    expect(
      Array.from(ruleFor(highlightCss, '.post-content mark a').declarations.entries())
    ).toEqual([
      ['color', 'var(--c-tint-hover)'],
      ['text-decoration', 'underline'],
      ['text-decoration-thickness', 'from-font'],
      ['text-underline-offset', '0.18em'],
    ]);
    expect(
      Array.from(ruleFor(highlightCss, '.post-content mark a:hover').declarations.entries())
    ).toEqual([['text-decoration-thickness', '2px']]);
    expect(tokens.light.get('--c-mark-fill')).toBe('rgba(255, 149, 0, 0.2)');
    expect(resolveValue(tokens.dark, '--c-mark-fill')).toBe('rgba(255, 159, 10, 0.28)');
    expect(resolveValue(tokens.darkByAttribute, '--c-mark-fill')).toBe('rgba(255, 159, 10, 0.28)');
  });

  test('keeps the underline, AA link color and hover thickness in both containers', () => {
    for (const container of ['post-content', 'site-page-content']) {
      expect(
        Array.from(ruleFor(highlightCss, `.${container} mark a`).declarations.entries()),
        container
      ).toEqual([
        ['color', 'var(--c-tint-hover)'],
        ['text-decoration', 'underline'],
        ['text-decoration-thickness', 'from-font'],
        ['text-underline-offset', '0.18em'],
      ]);
      expect(
        Array.from(ruleFor(highlightCss, `.${container} mark a:hover`).declarations.entries()),
        container
      ).toEqual([['text-decoration-thickness', '2px']]);
    }
  });

  test('uses only the declared literal vocabulary in this unit’s rule and token additions', () => {
    const added = highlightRules().filter(
      (rule) => !(BASE_HIGHLIGHT_SELECTORS as readonly string[]).includes(rule.selectors[0]!)
    );
    expect(added.map((rule) => rule.selectors[0]).sort()).toEqual(
      [...EXPECTED_ADDED_SELECTORS].sort()
    );
    const allowedVariables = new Set<string>([
      ...HL_FILL_TOKENS,
      '--c-mark-fill',
      '--c-tint-hover',
    ]);
    for (const rule of added) {
      const selector = rule.selectors[0]!;
      expect(selector).not.toMatch(/\[|:is\(|:where\(/);
      expect(Array.from(declarations(rule.body).keys())).not.toContain('style');
      for (const match of rule.body.matchAll(/var\((--[a-z0-9-]+)\)/g)) {
        expect(allowedVariables.has(match[1]!), `${selector}: ${match[1]}`).toBe(true);
      }
    }
    const tokenCss = readFileSync(TOKENS_PATH, 'utf8');
    const tokenDeclarations = [...tokenCss.matchAll(/(--c-hl-[a-z]+)\s*:\s*([^;]+);/g)].map(
      (match) => ({ token: match[1]!, value: match[2]!.trim() })
    );
    expect(tokenDeclarations).toHaveLength(18);
    for (const token of HL_FILL_TOKENS) {
      expect(tokenDeclarations.filter(({ token: name }) => name === token)).toHaveLength(3);
    }
    for (const { value } of tokenDeclarations) {
      expect(value).toMatch(/^rgba?\(\s*\d+\s*,\s*\d+\s*,\s*\d+\s*,\s*[\d.]+\s*\)$/);
    }
  });

  test('fails closed when the built content does not carry exactly the six highlight classes', () => {
    const classes = new Set<string>();
    for (const path of [
      ...markdownFiles(resolve(CONTENT_ROOT, 'posts')),
      ...markdownFiles(resolve(CONTENT_ROOT, 'pages')),
    ]) {
      const content = readFileSync(path, 'utf8');
      for (const match of content.matchAll(/class\s*=\s*["']([^"']*)["']/g)) {
        for (const name of match[1]!.split(/\s+/)) {
          if (name.startsWith('hl-')) classes.add(name);
        }
      }
    }
    expect([...classes].sort()).toEqual([...HL_CLASSES].sort());
    for (const name of classes) {
      for (const container of ['post-content', 'site-page-content']) {
        expect(() => ruleFor(highlightCss, `.${container} mark.${name}`)).not.toThrow();
      }
      expect(tokens.light.has(`--c-hl-${name.slice(3)}`), name).toBe(true);
    }
  });
});
