import type { BrowserAccount, BrowserDevice } from "../api";
import type { JustConnected } from "./HardwareHud";
import { HardwareHud } from "./HardwareHud";
import { YandexHomeCard } from "./YandexHomeCard";
import { HomeAssistantCard } from "./HomeAssistantCard";

/** Renders the cabinet «Устройства» section: devices, Yandex Home and Home Assistant cards. */
export function DevicesView({
  account,
  deviceBusy,
  justConnected,
  csrf,
  yandexHomeStatus,
  onRename,
  onRevoke,
  onRetry,
}: {
  account: BrowserAccount;
  deviceBusy: string;
  justConnected?: JustConnected;
  csrf: string;
  yandexHomeStatus?: string;
  onRename: (device: BrowserDevice) => Promise<void>;
  onRevoke: (device: BrowserDevice) => Promise<void>;
  onRetry: () => Promise<void>;
}) {
  return (
    <div class="cabinet-center-devices">
      <div class="deck-panel devices-banner">
        <div class="tuner-banner-glow" aria-hidden="true" />
        <p class="eyebrow">Аккаунт и подключения</p>
        <h1 class="devices-title">Устройства</h1>
        <p class="tuner-subtitle">RockCast, RockMobile, Яндекс Дом и Home Assistant</p>
      </div>
      <HardwareHud
        account={account}
        deviceBusy={deviceBusy}
        justConnected={justConnected}
        onRename={onRename}
        onRevoke={onRevoke}
      />
      <YandexHomeCard
        account={account}
        csrf={csrf}
        onChanged={onRetry}
        initialStatus={yandexHomeStatus}
      />
      <HomeAssistantCard csrf={csrf} />
    </div>
  );
}
