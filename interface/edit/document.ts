import { createSignal, onCleanup, type Accessor, type Setter } from "../core/signals.ts";

/** What there is to show about a document besides its text. */
export interface DocumentState {
  /** Goes up with every edit. */
  revision: number;
  /** Whether it changed since it was opened or last saved. */
  changed: boolean;
  canUndo: boolean;
  canRedo: boolean;
  length: number;
  lines: number;
  /** Where the main caret is, counted from one. */
  line: number;
  column: number;
  carets: number;
  /** How much is selected. */
  selected: number;
  /** How often what is searched for was found so far. Counting stops at 100,000. */
  matches: number;
  /** Which of them is selected, counted from one, or zero. */
  currentMatch: number;
  /** Whether the search is still going on. */
  searching: boolean;
  /** Whether what is searched for isn’t a pattern. */
  badPattern: boolean;
}

/** How a document behaves while someone writes in it. */
export interface DocumentManners {
  /** How many columns a tab is wide. */
  tabWidth?: number;
  /** What Tab puts in: tabs, or this many spaces. With `false`, Tab moves on to the next control. */
  indent?: "tabs" | number | false;
  /** Closes brackets and quotes as they are typed. */
  closeBrackets?: boolean;
  /** What starts a comment that goes on to the end of its line. */
  comment?: string;
  readOnly?: boolean;
}

export interface FindOptions {
  /** Whether the text is a regular expression. */
  pattern?: boolean;
  matchCase?: boolean;
  wholeWords?: boolean;
  /** Selects the first match from the caret on. */
  select?: boolean;
}

/** What a key or a menu can do to a document. */
export type DocumentCommand =
  | "undo"
  | "redo"
  | "selectAll"
  | "oneCaret"
  | "selectLine"
  | "addNextSame"
  | "selectSame"
  | "newLine"
  | "tab"
  | "indent"
  | "outdent"
  | "eraseBefore"
  | "eraseAfter"
  | "eraseWordBefore"
  | "eraseWordAfter"
  | "eraseLineBefore"
  | "eraseLineAfter"
  | "toggleComment"
  | "moveLinesUp"
  | "moveLinesDown"
  | "copyLinesUp"
  | "copyLinesDown"
  | "deleteLines"
  | "lineBelow"
  | "lineAbove"
  | "trimLineEnds"
  | "otherBracket"
  | "fold"
  | "unfold"
  | "foldAll"
  | "unfoldAll";

/** A text that `<textEditor>` shows. Places in it count the same units as places in a string. */
export interface TextDocument {
  /** The number Rust knows it by. */
  readonly id: number;
  readonly state: Accessor<DocumentState>;
  text(): string;
  selectedText(): string;
  /** Starts over with another text, as if it had just been opened. */
  open(text: string): void;
  /** Makes this the text, which can be undone. Only what is different changes, so carets and folds stay. */
  setText(text: string): void;
  /** Puts text in the place of what is selected. */
  insert(text: string): void;
  /** Changes several places at once, as one step to undo. */
  edit(edits: { start: number; end: number; text: string }[]): void;
  /** Every caret, from where its selection starts to where it is. */
  carets(): [anchor: number, head: number][];
  select(...carets: [anchor: number, head: number][]): void;
  /** Puts the caret in a line and column, which count from one. */
  goTo(line: number, column?: number): void;
  run(command: DocumentCommand): void;
  copy(): void;
  cut(): void;
  paste(): void;
  /** Marks everything that matches, in the whole document. An empty text stops that. */
  find(text: string, options?: FindOptions): void;
  findNext(): void;
  findPrevious(): void;
  selectMatches(): void;
  /** Replaces the match that is selected and goes on to the next one. */
  replace(text: string): void;
  /** Replaces every match, and returns how many there were. */
  replaceAll(text: string): number;
  /** Changes how it behaves. What is left out stays as it is. */
  behave(manners: DocumentManners): void;
  /** Says that what is there now was saved. */
  markSaved(): void;
  /** Marks words that aren’t in the dictionary of a language such as `"de_DE"`. Nothing happens without one. */
  checkSpelling(language: string | null): void;
  /** The word that is spelled wrong at a place, or at the caret. */
  misspelled(at?: number): [start: number, end: number] | null;
  suggestions(word: string): Promise<string[]>;
  /** Takes a word as right from now on. */
  learn(word: string): void;
}

const NOTHING: DocumentState = {
  revision: 0,
  changed: false,
  canUndo: false,
  canRedo: false,
  length: 0,
  lines: 1,
  line: 1,
  column: 1,
  carets: 1,
  selected: 0,
  matches: 0,
  currentMatch: 0,
  searching: false,
  badPattern: false,
};

interface Followed {
  state: Accessor<DocumentState>;
  set: Setter<DocumentState>;
  by: number;
}

const followed = new Map<number, Followed>();
const asked = new Map<number, (words: string[]) => void>();
let questions = 0;

adler.documentState = (id, state) => followed.get(id)?.set(state);
adler.suggested = (question, words) => {
  asked.get(question)?.(words);
  asked.delete(question);
};

function follow(id: number): Accessor<DocumentState> {
  let known = followed.get(id);
  if (!known) {
    const [state, set] = createSignal(NOTHING);
    followed.set(id, (known = { state, set, by: 0 }));
    adler.document(id, JSON.stringify({ do: "follow" }));
  }
  known.by++;
  return known.state;
}

function leave(id: number) {
  const known = followed.get(id)!;
  if (--known.by > 0) return;
  followed.delete(id);
  adler.document(id, JSON.stringify({ do: "leave" }));
}

/**
 * Makes a document from a text, which closes along with what made it, or gets hold of one from Rust by the number it arrives as.
 */
export function createDocument(from: string | number): TextDocument {
  const own = typeof from === "string";
  const id = own ? adler.openDocument(from) : from;
  const act = (does: string, more?: object) => adler.document(id, JSON.stringify({ do: does, ...more }));
  const state = follow(id);
  onCleanup(() => {
    leave(id);
    if (own) act("close");
  });
  return {
    id,
    state,
    text: () => act("text") as string,
    selectedText: () => act("selectedText") as string,
    open: (text) => void act("open", { text }),
    setText: (text) => void act("setText", { text }),
    insert: (text) => void act("insert", { text }),
    edit: (edits) => void act("edit", { edits: edits.map(({ start, end, text }) => [start, end, text]) }),
    carets: () => act("carets") as [number, number][],
    select: (...carets) => void act("select", { carets }),
    goTo: (line, column = 1) => void act("goTo", { line, column }),
    run: (command) => void act("run", { command }),
    copy: () => void act("copy"),
    cut: () => void act("cut"),
    paste: () => void act("paste"),
    find: (text, { pattern = false, matchCase = false, wholeWords = false, select = false } = {}) =>
      void act("find", { text, pattern, matchCase, wholeWords, here: select }),
    findNext: () => void act("findNext"),
    findPrevious: () => void act("findPrevious"),
    selectMatches: () => void act("selectMatches"),
    replace: (text) => void act("replace", { with: text }),
    replaceAll: (text) => act("replaceAll", { with: text }) as number,
    behave: (manners) => void act("behave", manners),
    markSaved: () => void act("saved"),
    checkSpelling: (language) => void act("checkSpelling", { language }),
    misspelled: (at) => act("misspelled", { at }) as [number, number] | null,
    suggestions: (word) =>
      new Promise((answer) => {
        asked.set(++questions, answer);
        act("suggest", { ask: questions, word });
      }),
    learn: (word) => void act("learn", { word }),
  };
}
