export const locales = [
  "system",
  "en",
  "de",
  "es",
  "fr",
  "it",
  "nl",
  "pl",
  "pt",
  "pt-BR",
  "cs",
  "el",
  "ru",
  "uk",
  "tr",
  "hi",
  "id",
  "vi",
  "ja",
  "ko",
  "zh",
] as const;
export type Locale = (typeof locales)[number];

export const defaultLocale: Locale = "system";

export const localeNames: Record<Locale, string> = {
  system: "System",
  en: "English",
  de: "Deutsch",
  es: "Español",
  fr: "Français",
  it: "Italiano",
  nl: "Nederlands",
  pl: "Polski",
  pt: "Português (Portugal)",
  "pt-BR": "Português (Brasil)",
  cs: "Čeština",
  el: "Ελληνικά",
  ru: "Русский",
  uk: "Українська",
  tr: "Türkçe",
  hi: "हिन्दी",
  id: "Bahasa Indonesia",
  vi: "Tiếng Việt",
  ja: "日本語",
  ko: "한국어",
  zh: "简体中文",
};

// Actual language codes (excluding "system")
export const languageCodes = [
  "en",
  "de",
  "es",
  "fr",
  "it",
  "nl",
  "pl",
  "pt",
  "pt-BR",
  "cs",
  "el",
  "ru",
  "uk",
  "tr",
  "hi",
  "id",
  "vi",
  "ja",
  "ko",
  "zh",
] as const;
export type LanguageCode = (typeof languageCodes)[number];

export function isValidLocale(locale: string): locale is Locale {
  return locales.includes(locale as Locale);
}

export function isValidLanguageCode(code: string): code is LanguageCode {
  return languageCodes.includes(code as LanguageCode);
}

// Best match for a BCP 47 tag: exact ("pt-BR") first, then the base language ("pt-AO" -> "pt").
export function matchLanguageCode(tag: string): LanguageCode | undefined {
  const lower = tag.toLowerCase();
  const find = (code: string) => languageCodes.find((c) => c.toLowerCase() === code);
  return find(lower) ?? find(lower.split("-")[0]);
}
