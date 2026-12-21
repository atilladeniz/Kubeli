"use client";

import { useEffect, useState, type ReactNode } from "react";
import { NextIntlClientProvider } from "next-intl";
import { useUIStore } from "@/lib/stores/ui-store";
import { getMessages } from "@/i18n/getMessages";
import type { Locale, LanguageCode } from "@/i18n/config";
import { defaultLocale, isValidLanguageCode, matchLanguageCode, toIntlLocale } from "@/i18n/config";

interface I18nProviderProps {
  children: ReactNode;
}

// Detect system language
async function detectSystemLanguage(): Promise<LanguageCode> {
  try {
    // Try Tauri plugin first
    if (typeof window !== "undefined" && ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)) {
      const { locale: osLocale } = await import("@tauri-apps/plugin-os");
      const detected = await osLocale();
      if (detected) {
        const match = matchLanguageCode(detected);
        if (match) return match;
      }
    }
  } catch {
    // Tauri not available
  }

  // Fallback to browser language
  if (typeof navigator !== "undefined") {
    const match = matchLanguageCode(navigator.language);
    if (match) return match;
  }

  return "en";
}

export function I18nProvider({ children }: I18nProviderProps) {
  const storeLocale = useUIStore((state) => state.settings.locale);
  const locale = storeLocale || defaultLocale;

  // Resolved language (actual language code, not "system")
  const [resolvedLanguage, setResolvedLanguage] = useState<LanguageCode>("en");
  const [messages, setMessages] = useState<Record<string, unknown>>(() => getMessages("en"));

  // Resolve system language on mount and when locale changes
  useEffect(() => {
    let isCancelled = false;

    async function resolveLanguage() {
      let lang: LanguageCode;

      if (locale === "system") {
        lang = await detectSystemLanguage();
      } else if (isValidLanguageCode(locale)) {
        lang = locale;
      } else {
        lang = "en";
      }

      if (!isCancelled) {
        setMessages(getMessages(lang));
        setResolvedLanguage(lang);
        // CSS text-transform and font selection depend on it (Turkish i/İ, Greek accents)
        document.documentElement.lang = toIntlLocale(lang);
      }
    }

    resolveLanguage();

    return () => {
      isCancelled = true;
    };
  }, [locale]);

  return (
    <NextIntlClientProvider
      locale={toIntlLocale(resolvedLanguage)}
      messages={messages}
      timeZone={Intl.DateTimeFormat().resolvedOptions().timeZone}
      now={new Date()}
    >
      {children}
    </NextIntlClientProvider>
  );
}

// Hook to get current locale setting
export function useLocale(): Locale {
  return useUIStore((state) => state.settings.locale) || defaultLocale;
}

// Hook to change locale
export function useChangeLocale() {
  return useUIStore((state) => state.setLocale);
}
