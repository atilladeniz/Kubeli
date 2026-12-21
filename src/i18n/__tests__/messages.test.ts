import { IntlMessageFormat } from "intl-messageformat";
import { languageCodes, matchLanguageCode, toIntlLocale } from "../config";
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
// Exact branches such as "=0" count too: they carry their own wording.
function argNames(ast: Ast): string[] {
  return ast.flatMap((node) => [
    // 0 = literal, 7 = "#"; every other node carries an argument name
    ...(node.type !== 0 && node.type !== 7 ? [node.value] : []),
    ...("options" in node
      ? Object.entries(node.options).flatMap(([branch, option]) => [
          ...(branch.startsWith("=") ? [`${node.value} ${branch}`] : []),
          ...argNames(option.value),
        ])
      : []),
  ]);
}

// Plural branches of a message, one list per plural argument.
function pluralBranches(ast: Ast): string[][] {
  return ast.flatMap((node) =>
    "options" in node && node.type === 6 // 6 = plural
      ? [Object.keys(node.options), ...Object.values(node.options).flatMap((o) => pluralBranches(o.value))]
      : []
  );
}

function format(lang: (typeof languageCodes)[number], key: string, values: Record<string, number>) {
  const message = Object.fromEntries(leaves(getMessages(lang)))[key];
  return new IntlMessageFormat(message, toIntlLocale(lang)).format(values);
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

describe("plurals", () => {
  it.each(languageCodes)("%s has a branch for every form its whole numbers need", (lang) => {
    const rules = new Intl.PluralRules(toIntlLocale(lang));
    const needed = new Set(Array.from({ length: 200 }, (_, n) => rules.select(n)));
    for (const [key, message] of leaves(getMessages(lang))) {
      for (const branches of pluralBranches(new IntlMessageFormat(message, lang).getAst())) {
        const missing = [...needed].filter((form) => !branches.includes(form));
        // "one" may be left out where "other" reads the same, few/many may not
        expect({ key, missing: missing.filter((form) => form !== "one") }).toEqual({ key, missing: [] });
      }
    }
  });

  it.each([
    ["ru", "createResource.lintErrors", { count: 1 }, "1 ошибка"],
    ["ru", "createResource.lintErrors", { count: 22 }, "22 ошибки"],
    ["ru", "createResource.lintErrors", { count: 11 }, "11 ошибок"],
    ["es", "diagram.nodes", { count: 1 }, "1 nodo"],
    ["it", "diagram.edges", { count: 2 }, "2 archi"],
    ["pt", "common.selected", { count: 1 }, "1 selecionado"],
    ["de", "secrets.certExpiresInDays", { days: 1 }, "Läuft in 1 Tag ab"],
    // Number of forwards, not number of clusters
    ["tr", "navigation.portForwardsAllOther", { count: 3 }, "Diğer cluster'larda 3 yönlendirme"],
  ] as const)("%s %s %j", (lang, key, values, expected) => {
    expect(format(lang, key, values)).toBe(expected);
  });
});

describe("matchLanguageCode", () => {
  it.each([
    ["pt-BR", "pt-BR"],
    ["pt-br", "pt-BR"],
    ["pt-Latn-BR", "pt-BR"],
    ["pt-BR-u-nu-latn", "pt-BR"],
    ["pt-PT", "pt"],
    ["de-AT", "de"],
    ["zh-Hans-CN", "zh"],
    ["sv-SE", undefined],
    ["not a tag", undefined],
  ])("maps %s to %s", (tag, expected) => {
    expect(matchLanguageCode(tag)).toBe(expected);
  });
});
