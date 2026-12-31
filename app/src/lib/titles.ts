// The owner's rule for titles, buttons, menus and labels: capitalise every word except small ones like "the" or "from".
// The first and last word always get a capital. Sentences are written normally. Used by the tests.
const SMALL = new Set("a an the and but or nor for of to in on at by from with as per via through".split(" "));
/** Names that are written in small letters on purpose. */
const NAMES = new Set(["llama.cpp"]);

/** The words of a title that break the rule. */
export function wrongWords(title: string): string[] {
  // Parts after a colon or full stop begin anew. Hyphenated words count one by one.
  // Units in brackets, such as (words/s), stay as they are.
  return title.replace(/\([^)]*\)/g, "").split(/[:.?!]\s+/).flatMap((part) => {
    const words = part.split(/[\s\-–]+/).map((word) => word.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "")).filter(Boolean);
    return words.filter((word, i) => {
      if (NAMES.has(word) || !/^\p{L}/u.test(word)) return false;
      const small = SMALL.has(word.toLowerCase()) && i > 0 && i < words.length - 1;
      return small ? word !== word.toLowerCase() : /^\p{Ll}/u.test(word);
    });
  });
}
