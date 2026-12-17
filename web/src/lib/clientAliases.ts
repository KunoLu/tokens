export const KILO_CLIENT_IDS = ["kilo", "kilocode"] as const;

export function normalizeClientId(id: string): string {
  return id === KILO_CLIENT_IDS[1] ? KILO_CLIENT_IDS[0] : id;
}
