import { useTranslations } from "next-intl";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { useUIStore, type PortForwardBrowserBehavior, type StartupBehavior } from "@/lib/stores/ui-store";
import { SettingSection } from "./SettingSection";

export function GeneralTab() {
  const t = useTranslations("settings");
  const settings = useUIStore((s) => s.settings);
  const updateSettings = useUIStore((s) => s.updateSettings);

  return (
    <div className="space-y-6">
      <SettingSection
        title={t("defaultNamespace.title")}
        description={t("defaultNamespace.description")}
      >
        <Input
          value={settings.defaultNamespace}
          onChange={(e) =>
            updateSettings({ defaultNamespace: e.target.value })
          }
          placeholder={t("defaultNamespace.placeholder")}
          className="w-48"
        />
      </SettingSection>

      <Separator />

      <SettingSection
        title={t("refreshInterval.title")}
        description={t("refreshInterval.description")}
      >
        <Select
          value={settings.refreshInterval.toString()}
          onValueChange={(value) =>
            updateSettings({ refreshInterval: parseInt(value) })
          }
        >
          <SelectTrigger className="w-32">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="5">{t("refreshInterval.seconds", { count: 5 })}</SelectItem>
            <SelectItem value="10">{t("refreshInterval.seconds", { count: 10 })}</SelectItem>
            <SelectItem value="30">{t("refreshInterval.seconds", { count: 30 })}</SelectItem>
            <SelectItem value="60">{t("refreshInterval.minute")}</SelectItem>
            <SelectItem value="300">{t("refreshInterval.minutes", { count: 5 })}</SelectItem>
          </SelectContent>
        </Select>
      </SettingSection>

      <Separator />

      <SettingSection
        title={t("metricsRefreshInterval.title")}
        description={t("metricsRefreshInterval.description")}
      >
        <Select
          value={settings.metricsRefreshInterval.toString()}
          onValueChange={(value) =>
            updateSettings({ metricsRefreshInterval: parseInt(value) })
          }
        >
          <SelectTrigger className="w-32">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="5">{t("refreshInterval.seconds", { count: 5 })}</SelectItem>
            <SelectItem value="10">{t("refreshInterval.seconds", { count: 10 })}</SelectItem>
            <SelectItem value="15">{t("refreshInterval.seconds", { count: 15 })}</SelectItem>
            <SelectItem value="30">{t("refreshInterval.seconds", { count: 30 })}</SelectItem>
            <SelectItem value="60">{t("refreshInterval.minute")}</SelectItem>
            <SelectItem value="300">{t("refreshInterval.minutes", { count: 5 })}</SelectItem>
            {/* 0 keeps the manual refresh button as the only trigger */}
            <SelectItem value="0">{t("metricsRefreshInterval.disabled")}</SelectItem>
          </SelectContent>
        </Select>
      </SettingSection>

      <Separator />

      <SettingSection
        title={t("portForwardBrowser.title")}
        description={t("portForwardBrowser.description")}
      >
        <Select
          value={settings.portForwardOpenBrowser || "ask"}
          onValueChange={(value) =>
            updateSettings({
              portForwardOpenBrowser: value as PortForwardBrowserBehavior,
            })
          }
        >
          <SelectTrigger className="w-32">
            <SelectValue placeholder={t("portForwardBrowser.ask")} />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="ask">{t("portForwardBrowser.ask")}</SelectItem>
            <SelectItem value="always">{t("portForwardBrowser.always")}</SelectItem>
            <SelectItem value="never">{t("portForwardBrowser.never")}</SelectItem>
          </SelectContent>
        </Select>
      </SettingSection>

      <Separator />

      <SettingSection
        title={t("startup.title")}
        description={t("startup.description")}
      >
        <Select
          value={settings.startupBehavior}
          onValueChange={(value) =>
            updateSettings({
              startupBehavior: value as StartupBehavior,
            })
          }
        >
          <SelectTrigger className="w-auto min-w-48">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="reconnect">{t("startup.reconnect")}</SelectItem>
            <SelectItem value="selector">{t("startup.selector")}</SelectItem>
          </SelectContent>
        </Select>
      </SettingSection>

      <Separator />

      <SettingSection
        title={t("autoCheckUpdates.title")}
        description={t("autoCheckUpdates.description")}
      >
        <Switch
          aria-label={t("autoCheckUpdates.title")}
          checked={settings.autoCheckUpdates}
          onCheckedChange={(checked) =>
            updateSettings({ autoCheckUpdates: checked })
          }
        />
      </SettingSection>

      <Separator />

      <SettingSection
        title={t("autoInstallUpdates.title")}
        description={t("autoInstallUpdates.description")}
      >
        <Switch
          checked={settings.autoInstallUpdates}
          disabled={!settings.autoCheckUpdates}
          onCheckedChange={(checked) =>
            updateSettings({ autoInstallUpdates: checked })
          }
        />
      </SettingSection>
    </div>
  );
}
