const KILO_CLIENT_IDS = ["kilo", "kilocode"] as const;

export function normalizeClientId(id: string): string {
  return id === KILO_CLIENT_IDS[1] ? KILO_CLIENT_IDS[0] : id;
}

/** Include the legacy spelling when matching raw keys in stored JSON. */
export function matchingClientIds(id: string): readonly string[] {
  return normalizeClientId(id) === KILO_CLIENT_IDS[0] ? KILO_CLIENT_IDS : [id];
}
