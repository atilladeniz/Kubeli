import { act, render, screen, waitFor } from "@testing-library/react";
import { useUIStore } from "@/lib/stores/ui-store";
import { I18nProvider } from "../I18nProvider";

const osLocale = jest.fn();
jest.mock("@tauri-apps/plugin-os", () => ({ locale: () => osLocale() }));

// use-intl is ESM-only and does not load under Jest; expose what it is given.
jest.mock("next-intl", () => ({
  NextIntlClientProvider: ({ locale, messages }: { locale: string; messages: { common: { save: string } } }) => (
    <span data-testid="intl" data-locale={locale}>{messages.common.save}</span>
  ),
}));

function renderWith(locale: "system" | "tr" | "pt", browserLanguage: string) {
  jest.spyOn(navigator, "language", "get").mockReturnValue(browserLanguage);
  act(() => useUIStore.getState().updateSettings({ locale }));
  render(<I18nProvider>{null}</I18nProvider>);
}

describe("I18nProvider", () => {
  const win = window as unknown as Record<string, unknown>;

  beforeEach(() => {
    win.__TAURI_INTERNALS__ = {};
    osLocale.mockReset();
  });

  afterEach(() => {
    delete win.__TAURI_INTERNALS__;
    jest.restoreAllMocks();
  });

  it("prefers the OS language over the webview language", async () => {
    osLocale.mockResolvedValue("pt-BR");
    renderWith("system", "en-US");
    await waitFor(() => expect(screen.getByTestId("intl")).toHaveTextContent("Salvar"));
    expect(document.documentElement.lang).toBe("pt-BR");
  });

  it("falls back to the webview language when the OS lookup fails", async () => {
    osLocale.mockRejectedValue(new Error("not allowed"));
    renderWith("system", "fr-FR");
    await waitFor(() => expect(document.documentElement.lang).toBe("fr"));
  });

  it("falls back to English for unsupported languages", async () => {
    osLocale.mockResolvedValue("sv-SE");
    renderWith("system", "sv-SE");
    await waitFor(() => expect(document.documentElement.lang).toBe("en"));
  });

  it("uses the chosen language and follows a switch", async () => {
    renderWith("tr", "en-US");
    await waitFor(() => expect(document.documentElement.lang).toBe("tr"));
    act(() => useUIStore.getState().updateSettings({ locale: "pt" }));
    await waitFor(() => expect(document.documentElement.lang).toBe("pt-PT"));
    expect(screen.getByTestId("intl")).toHaveTextContent("Guardar");
    expect(screen.getByTestId("intl")).toHaveAttribute("data-locale", "pt-PT");
    expect(osLocale).not.toHaveBeenCalled();
  });
});
