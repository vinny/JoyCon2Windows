export type ButtonLayout = "xbox" | "nintendo";

export type TransportMode = "ble_native" | "winusb_direct";

export interface SideStatus {
  connected: boolean;
  battery_percent: number | null;
  is_charging: boolean;
  address: string | null;
}

export interface DiscoveredDevice {
  address: number;
  address_formatted: string;
  address_is_random: boolean;
  name: string;
  side: "left" | "right";
  rssi: number;
}

export interface AppStatus {
  left: SideStatus;
  right: SideStatus;
  layout: ButtonLayout;
  transport_mode: TransportMode;
  nominal_hz: number;
  deadzone_percent: number;
  inactivity_minutes: number;
  minimize_to_tray: boolean;
  rumble_enabled: boolean;
  vigem_installed: boolean;
  vigem_download_url: string;
  scanning: boolean;
  last_error: string | null;
  trusted_addresses: string[];
  pending_devices: DiscoveredDevice[];
}

export interface WinUsbDongleInfo {
  vendor_id: number;
  product_id: number;
  manufacturer: string;
  product: string;
  winusb_ready: boolean;
  compatible: boolean;
  incompatibility_reason: string | null;
}

export interface PersistedPrefs {
  layout: ButtonLayout;
  transport_mode: TransportMode;
  deadzone_percent: number;
  inactivity_minutes: number;
  minimize_to_tray: boolean;
  rumble_enabled: boolean;
  trusted_addresses: string[];
}
