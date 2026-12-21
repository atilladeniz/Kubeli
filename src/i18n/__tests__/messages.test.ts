import { IntlMessageFormat } from "intl-messageformat";
import { languageCodes, matchLanguageCode } from "../config";
import { getMessages } from "../getMessages";

// Flattens nested catalogs to "ns.key" paths; arrays count as one leaf.
function keyPaths(obj: Record<string, unknown>, prefix = ""): string[] {
  return Object.entries(obj).flatMap(([key, value]) =>
    value && typeof value === "object" && !Array.isArray(value)
      ? keyPaths(value as Record<string, unknown>, `${prefix}${key}.`)
      : [`${prefix}${key}`]
  );
}

type Ast = ReturnType<IntlMessageFormat["getAst"]>;

function leaves(obj: Record<string, unknown>, prefix = ""): [string, string][] {
  return Object.entries(obj).flatMap(([key, value]): [string, string][] =>
    value && typeof value === "object"
      ? leaves(value as Record<string, unknown>, `${prefix}${key}.`)
      : [[`${prefix}${key}`, String(value)]]
  );
}

// Argument names used in a message, including those inside plural branches.
function argNames(ast: Ast): string[] {
  return ast.flatMap((node) => [
    // 0 = literal, 7 = "#"; every other node carries an argument name
    ...(node.type !== 0 && node.type !== 7 ? [node.value] : []),
    ...("options" in node
      ? Object.values(node.options).flatMap((option) => argNames(option.value))
      : []),
  ]);
}

function messageArgs(lang: (typeof languageCodes)[number]) {
  return Object.fromEntries(
    leaves(getMessages(lang)).map(([key, message]) => [
      key,
      [...new Set(argNames(new IntlMessageFormat(message, lang).getAst()))].sort(),
    ])
  );
}

describe("message catalogs", () => {
  const enKeys = keyPaths(getMessages("en")).sort();

  it.each(languageCodes.filter((lang) => lang !== "en"))(
    "%s has exactly the same keys as en",
    (lang) => {
      expect(keyPaths(getMessages(lang)).sort()).toEqual(enKeys);
    }
  );

  it.each(languageCodes.filter((lang) => lang !== "en"))(
    "%s messages parse and use the same arguments as en",
    (lang) => {
      expect(messageArgs(lang)).toEqual(messageArgs("en"));
    }
  );
});

describe("matchLanguageCode", () => {
  it.each([
    ["pt-BR", "pt-BR"],
    ["pt-br", "pt-BR"],
    ["pt-PT", "pt"],
    ["de-AT", "de"],
    ["zh-Hans-CN", "zh"],
    ["sv-SE", undefined],
  ])("maps %s to %s", (tag, expected) => {
    expect(matchLanguageCode(tag)).toBe(expected);
  });
});
