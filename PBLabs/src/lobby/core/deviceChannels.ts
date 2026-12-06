import { isMobileDevice } from "../../gameplay/settings.ts";

export type ChannelPlatformKind = "desktop" | "mobile" | "cross" | "clan";

export interface ChannelPlatformMeta {
  kind: ChannelPlatformKind;
  name: string;
  shortTag: string;
  badgeLabel: string;
  hint: string;
}

export interface PublicChannelDef {
  slot: 1 | 2 | 3;
  index: number;
  kind: "desktop" | "mobile" | "cross";
  name: string;
  fullTitle: string;
  badgeLabel: string;
  subtitle: string;
}

/**
 * Exactly 3 public matchmaking channels exposed across Classic, Neon Desktop, and Neon Mobile UIs,
 * aligned 1:1 with the 3 live VPS external 3D bot services (index 0 -> @1, index 5 -> @6, index 9 -> @10).
 */
export const PUBLIC_CHANNELS: readonly PublicChannelDef[] = [
  {
    slot: 1,
    index: 0,
    kind: "desktop",
    name: "PC",
    fullTitle: "PC — Desktop",
    badgeLabel: "🖥 PC",
    subtitle: "Khusus PC / Laptop (Mouse & Keyboard)",
  },
  {
    slot: 2,
    index: 5,
    kind: "mobile",
    name: "Mobile",
    fullTitle: "Mobile — HP / Android",
    badgeLabel: "📱 Mobile",
    subtitle: "Khusus Android & HP (Sentuh & Gyro)",
  },
  {
    slot: 3,
    index: 9,
    kind: "cross",
    name: "Cross-Play",
    fullTitle: "Cross-Play — Semua Perangkat",
    badgeLabel: "⚔ Cross-Play",
    subtitle: "Bebas gabung pemain PC & Mobile bersama",
  },
];

const CHANNEL_NAMES: Record<number, string> = {
  0: "PC",
  1: "PC",
  2: "PC",
  3: "PC",
  4: "PC",
  5: "Mobile",
  6: "Mobile",
  7: "Mobile",
  8: "Mobile",
  9: "Cross-Play",
  10: "Cross-Play",
};

export function publicChannelsForCount(total: number): PublicChannelDef[] {
  if (total <= 0) return [];
  const matched = PUBLIC_CHANNELS.filter((c) => c.index < total);
  if (matched.length === PUBLIC_CHANNELS.length) return matched;
  // Unit tests or minimal mock servers with fewer than 10 channels: expose up to 3 indices starting at 0.
  return Array.from({ length: Math.min(total, 3) }, (_, i) => {
    const template = PUBLIC_CHANNELS[i];
    return { ...template, index: i };
  });
}

export function defaultPublicChannelIndex(total = 10, isMobile = isMobileClient()): number {
  const list = publicChannelsForCount(total || 10);
  if (isMobile) {
    return list.find((c) => c.kind === "mobile")?.index ?? list[0]?.index ?? 0;
  }
  return list.find((c) => c.kind === "desktop")?.index ?? list[0]?.index ?? 0;
}

export function isMobileClient(): boolean {
  if (typeof window !== "undefined") {
    try {
      const q = new URLSearchParams(window.location.search).get("lobby");
      if (q === "mobile") return true;
      if (q === "desktop") return false;
    } catch { /* ignore */ }
  }
  return isMobileDevice();
}

/**
 * Separates Desktop, Mobile, and Cross-Play matchmaking channels:
 * - Channel 1..5 (index 0..4): Desktop / PC (public wire index 0)
 * - Channel 6..9 (index 5..8): Mobile / HP (public wire index 5)
 * - Channel 10+ (index 9+): Cross-Play (PC & Mobile), unless channel type === 4 (Clan)
 */
export function channelMeta(index: number, chType = 0): ChannelPlatformMeta {
  if (chType === 4) {
    return {
      kind: "clan",
      name: "Clan War Arena",
      shortTag: "Klan",
      badgeLabel: "🛡 Klan",
      hint: "Pertandingan Klan (PC & HP)",
    };
  }
  const pub = PUBLIC_CHANNELS.find((c) => c.index === index);
  if (pub) {
    return {
      kind: pub.kind,
      name: pub.name,
      shortTag: pub.name,
      badgeLabel: pub.badgeLabel,
      hint: pub.subtitle,
    };
  }
  const name = CHANNEL_NAMES[index] ?? `Channel ${index + 1}`;
  if (index >= 0 && index <= 4) {
    return {
      kind: "desktop",
      name,
      shortTag: "PC",
      badgeLabel: "🖥 PC",
      hint: "Khusus PC / Laptop (Mouse & Keyboard)",
    };
  }
  if (index >= 5 && index <= 8) {
    return {
      kind: "mobile",
      name,
      shortTag: "Mobile",
      badgeLabel: "📱 Mobile",
      hint: "Khusus Android & HP (Sentuh & Gyro)",
    };
  }
  return {
    kind: "cross",
    name,
    shortTag: "Cross-Play",
    badgeLabel: "⚔ Cross-Play",
    hint: "Bebas gabung pemain PC & Mobile bersama",
  };
}

export function canEnterChannel(
  index: number,
  chType = 0,
  isMobile = isMobileClient(),
): { allowed: boolean; reason?: string } {
  const meta = channelMeta(index, chType);
  if (meta.kind === "mobile" && !isMobile) {
    return {
      allowed: false,
      reason: `Channel ${meta.name} khusus pemain Mobile / Android. Silakan pilih channel PC atau Cross-Play.`,
    };
  }
  if (meta.kind === "desktop" && isMobile) {
    return {
      allowed: false,
      reason: `Channel ${meta.name} khusus pemain PC / Desktop. Silakan pilih channel Mobile atau Cross-Play.`,
    };
  }
  return { allowed: true };
}
