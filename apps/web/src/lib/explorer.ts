export const API = process.env.NEXT_PUBLIC_STRESSLAB_API_URL ?? "http://127.0.0.1:8787";

export type ExplorerRow = {
  account: string | null; market: string | null; venue: string | null;
  position_count: number; account_count: number; market_count: number;
  gross_exposure: number; net_exposure: number; long_exposure: number; short_exposure: number;
  quantity: number | null; entry_price: number | null; reference_price: number | null;
  liquidation_price: number | null; account_mode: string | null; leverage: number | null;
};
export type ExplorerPage = { date: string; total: number; limit: number; offset: number; venues: string[]; items: ExplorerRow[] };
export type LocalSnapshot = { date: string; positions: boolean; account_values: boolean };

export async function getJson<T>(path: string, signal?: AbortSignal): Promise<T> {
  const response = await fetch(`${API}${path}`, { signal });
  if (!response.ok) throw new Error(await response.text());
  return response.json() as Promise<T>;
}
export function formatMoney(value: number | null | undefined) {
  return value == null ? "Unavailable" : new Intl.NumberFormat("en-US", {
    style: "currency", currency: "USD", maximumFractionDigits: 2,
  }).format(value);
}
export function maskWallet(value: string) {
  return value.length > 14 ? `${value.slice(0, 6)}…${value.slice(-4)}` : value;
}
export function explorerPath(date: string, resource: string, params: URLSearchParams) {
  return `/api/v1/explorer/${encodeURIComponent(date)}/${resource}?${params}`;
}
