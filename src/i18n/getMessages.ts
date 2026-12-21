import type { LanguageCode } from "./config";

import deMessages from "./messages/de.json";
import enMessages from "./messages/en.json";
import esMessages from "./messages/es.json";
import frMessages from "./messages/fr.json";
import itMessages from "./messages/it.json";
import nlMessages from "./messages/nl.json";
import koMessages from "./messages/ko.json";
import plMessages from "./messages/pl.json";
import ptMessages from "./messages/pt.json";
import ptBRMessages from "./messages/pt-BR.json";
import csMessages from "./messages/cs.json";
import ruMessages from "./messages/ru.json";
import ukMessages from "./messages/uk.json";
import elMessages from "./messages/el.json";
import trMessages from "./messages/tr.json";
import hiMessages from "./messages/hi.json";
import idMessages from "./messages/id.json";
import viMessages from "./messages/vi.json";
import jaMessages from "./messages/ja.json";
import zhMessages from "./messages/zh.json";

const MESSAGE_MAP: Record<LanguageCode, Record<string, unknown>> = {
  en: enMessages,
  de: deMessages,
  es: esMessages,
  fr: frMessages,
  it: itMessages,
  nl: nlMessages,
  pl: plMessages,
  pt: ptMessages,
  "pt-BR": ptBRMessages,
  cs: csMessages,
  el: elMessages,
  ru: ruMessages,
  uk: ukMessages,
  tr: trMessages,
  hi: hiMessages,
  id: idMessages,
  vi: viMessages,
  ja: jaMessages,
  ko: koMessages,
  zh: zhMessages,
};

export function getMessages(lang: LanguageCode): Record<string, unknown> {
  return MESSAGE_MAP[lang] ?? enMessages;
}
