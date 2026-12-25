/** The themes of the app. The text of a book uses the same colors. */
export const THEMES = ["light", "sepia", "dark"] as const;
/** The fonts for the text. `book` keeps the ones that the book asks for. */
export const FONTS = ["book", "serif", "sans"] as const;
/** How the text moves. */
export const FLOWS = ["pages", "scroll"] as const;

/** A range of a number that a person can choose. */
export interface NumberChoice {
  readonly min: number;
  readonly max: number;
  readonly step: number;
}

/** The numbers that a person can choose. */
export const NUMBERS = {
  /** Size of the text, in percent of the normal one. */
  size: { min: 70, max: 220, step: 10 },
  /** Height of a line, in percent of the size of the text. */
  lineHeight: { min: 120, max: 220, step: 10 },
  /** Longest line, in characters. A longer line leaves less margin. */
  lineLength: { min: 40, max: 100, step: 5 },
} as const satisfies Record<string, NumberChoice>;

/** One of the {@link NUMBERS}. */
export type NumberName = keyof typeof NUMBERS;

/** How a person wants to read. */
export interface ReadingStyle {
  readonly theme: (typeof THEMES)[number];
  readonly font: (typeof FONTS)[number];
  readonly flow: (typeof FLOWS)[number];
  readonly size: number;
  readonly lineHeight: number;
  readonly lineLength: number;
  readonly justify: boolean;
}

/** The style of a new installation. */
export const DEFAULT_STYLE: ReadingStyle = {
  theme: "light",
  font: "book",
  flow: "pages",
  size: 110,
  lineHeight: 160,
  lineLength: 65,
  justify: true,
};

/** The colors of a page, which come from the tokens of the theme. */
export interface PageColors {
  readonly text: string;
  readonly surface: string;
  readonly accent: string;
}

function choice<Value extends string>(
  values: readonly Value[],
  value: unknown,
  otherwise: Value,
): Value {
  return values.find((known) => known === value) ?? otherwise;
}

/**
 * Keeps a number inside its limits and on one of its steps.
 *
 * @param name - What the number is for.
 * @param value - The number.
 */
export function limitNumber(name: NumberName, value: number): number {
  const { min, max, step } = NUMBERS[name];
  return Math.min(max, Math.max(min, Math.round(value / step) * step));
}

/**
 * Reads a stored style. A part that is missing or wrong becomes the default.
 *
 * @param stored - The value of the backend.
 */
export function readStyle(stored: unknown): ReadingStyle {
  const values = (typeof stored === "object" && stored !== null ? stored : {}) as Record<
    string,
    unknown
  >;
  const number = (name: NumberName): number => {
    const value = values[name];
    return typeof value === "number" && Number.isFinite(value)
      ? limitNumber(name, value)
      : DEFAULT_STYLE[name];
  };
  return {
    theme: choice(THEMES, values["theme"], DEFAULT_STYLE.theme),
    font: choice(FONTS, values["font"], DEFAULT_STYLE.font),
    flow: choice(FLOWS, values["flow"], DEFAULT_STYLE.flow),
    size: number("size"),
    lineHeight: number("lineHeight"),
    lineLength: number("lineLength"),
    justify: typeof values["justify"] === "boolean" ? values["justify"] : DEFAULT_STYLE.justify,
  };
}

/** The base size of the text, in pixels, before the choice of the person. */
const BASE_SIZE = 16;
/** Width of a normal character, in parts of the size of the text. */
const CHARACTER_WIDTH = 0.5;

const FAMILIES = {
  serif: `"Iowan Old Style", "Palatino Linotype", Palatino, "Noto Serif", "Liberation Serif", Georgia, serif`,
  sans: `system-ui, "Segoe UI", Roboto, "Noto Sans", "Liberation Sans", sans-serif`,
} as const;

/** The longest line, in pixels. */
export function lineWidth(style: ReadingStyle): number {
  return Math.round(((BASE_SIZE * style.size) / 100) * CHARACTER_WIDTH * style.lineLength);
}

/**
 * Writes the styles that go into each page of a book.
 *
 * @param style - The choices of the person.
 * @param colors - The colors of the theme.
 */
export function pageStyles(style: ReadingStyle, colors: PageColors): string {
  const family = style.font === "book" ? null : FAMILIES[style.font];
  const recolored =
    style.theme === "light"
      ? ""
      : `body, body *:not(img, svg, svg *, video) {
          color: inherit !important; background-color: transparent !important;
          border-color: currentColor !important;
        }`;
  return `
    html {
      color: ${colors.text}; background: ${colors.surface};
      font-size: ${(BASE_SIZE * style.size) / 100}px !important;
      font-family: ${family ?? FAMILIES.serif};
      -webkit-text-size-adjust: none; text-size-adjust: none;
    }
    body {
      font-size: 1rem; line-height: ${style.lineHeight / 100};
      color: inherit !important; background-color: transparent !important;
    }
    ${recolored}
    ${family ? `body, body *:not(pre, pre *, code, kbd, samp, math, math *) { font-family: ${family} !important; }` : ""}
    p, li, blockquote, dd {
      line-height: ${style.lineHeight / 100} !important;
      text-align: ${style.justify ? "justify" : "start"};
      hyphens: ${style.justify ? "auto" : "manual"}; -webkit-hyphens: ${style.justify ? "auto" : "manual"};
      hanging-punctuation: allow-end last; orphans: 2; widows: 2;
    }
    [align="left"] { text-align: left; } [align="right"] { text-align: right; }
    [align="center"] { text-align: center; }
    a:any-link { color: ${colors.accent} !important; text-decoration-thickness: 1px; }
    ::selection { background: color-mix(in srgb, ${colors.accent} 30%, transparent); }
    ::highlight(found) { background: color-mix(in srgb, ${colors.accent} 35%, transparent); }
    pre { white-space: pre-wrap !important; }
  `.replace(/^\s+/, "");
}
