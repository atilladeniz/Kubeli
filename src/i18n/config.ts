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

// Best match for a BCP 47 tag: language and region first ("pt-Latn-BR" -> "pt-BR"),
// then the language alone ("pt-AO" -> "pt").
export function matchLanguageCode(tag: string): LanguageCode | undefined {
  let locale: Intl.Locale;
  try {
    locale = new Intl.Locale(tag);
  } catch {
    return undefined;
  }
  const { language, region } = locale;
  return (
    languageCodes.find((code) => code === `${language}-${region}`) ??
    languageCodes.find((code) => code === language)
  );
}

// Tag for Intl and <html lang>. A bare "pt" means Brazilian conventions there.
export function toIntlLocale(lang: LanguageCode): string {
  return lang === "pt" ? "pt-PT" : lang;
}
