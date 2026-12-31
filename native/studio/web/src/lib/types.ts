export interface IconMeta {
  provider_id: string;
  paired: boolean;
  file?: string;
  dark_file?: string;
  light_file?: string;
  light_bg: boolean;
  dark_light_bg: boolean;
}

export interface GflowStatus {
  installed: boolean;
  binary_path: string | null;
  version: string | null;
  latest_version: string | null;
  update_available: boolean;
  authenticated: boolean;
  auth_detail: string;
  credits: string | null;
  submodule_present: boolean;
  uv_available: boolean;
}

export interface ConnectionItem {
  name: string;
  provider?: string;
  adapter?: string;
  base_url?: string;
  configured?: boolean;
  enabled?: boolean;
  models?: Array<string>;
  routes?: Record<string, Array<string>>;
  icon?: IconMeta;
}

export interface ProviderSummary {
  total: number;
  api: number;
  max_tier?: string | null;
  modalities?: Array<string>;
}

export interface ProviderItem {
  id: string;
  name: string;
  category: string;
  docs: string;
  website?: string;
  base_url?: string;
  icon: IconMeta;
  connection_count: number;
  total_models: number;
  api_models: number;
  max_tier?: string | null;
  modalities?: Array<string>;
  auth_kinds?: Array<string>;
}

export interface ModelItem {
  provider: string;
  id: string;
  name: string;
  modes: Array<string>;
  engine: string;
  availability: string;
  unit_usd?: number | null;
  note?: string | null;
  prompt_rule?: string;
  controls?: Array<string>;
  required?: Array<string> | null;
  bindings?: Record<string, string> | null;
  public_urls?: boolean;
  parameters?: Record<
    string,
    { type?: string; values?: Array<number | string | boolean>; min?: number; max?: number }
  > | null;
  limits?: {
    unit_usd?: number | null;
    parameters?: Record<string, { type?: string }>;
  };
  icon?: IconMeta;
}

export interface VerifiedProgress {
  current: number;
  total?: number;
  unit: string;
  source: string;
}

export interface PreviewEvent {
  seq: number;
  request_id: string;
  modality: string;
  phase: string;
  progress?: VerifiedProgress;
  preview_asset_id?: string;
  preview_mime?: string;
  label: string;
  is_real_preview: boolean;
  timestamp: string;
  terminal_reason?: string;
}

export interface JobItem {
  request_id: string;
  status: string;
  provider?: string;
  connection?: string;
  model?: string;
  mode?: string;
  created_at?: string;
  updated_at?: string;
  output_count?: number;
  cost_usd?: number | null;
  icon?: IconMeta;
}

export interface LibraryItem {
  mime_type?: string;
  output_id: string;
  request_id?: string;
  kind: string;
  mime?: string;
  path?: string;
  width?: number;
  height?: number;
  duration_ms?: number;
  bytes?: number;
  provider?: string;
  connection?: string;
  model?: string;
  prompt?: string;
  cost_usd?: number | null;
  created_at?: string;
  icon?: IconMeta;
  receipt_meta?: {
    provider?: string;
    model?: string;
    cost_usd?: number | null;
    status?: string;
  };
}

export function isJson(value: unknown): value is JsonValue {
  if (value === null || typeof value === "string" || typeof value === "boolean") {
    return true;
  }
  if (typeof value === "number") {
    return Number.isFinite(value);
  }
  return typeof value === "object" && Object.values(value).every(isJson);
}

export type JsonValue = string | number | boolean | null | JsonObject | Array<JsonValue>;

export interface JsonObject {
  [key: string]: JsonValue;
}

export interface GroupSpend {
  key: string;
  provider: string;
  requests: number;
  outputs: number;
  cost_usd: number;
}

export interface UsageSummary {
  utc_date: string;
  utc_month: string;
  total_cost_usd: number;
  daily_cost_usd: number;
  monthly_cost_usd: number;
  request_count: number;
  costed_requests: number;
  output_count: number;
  avg_cost_per_output_usd: number | null;
  by_provider: Array<GroupSpend>;
  by_model: Array<GroupSpend>;
  recent: Array<{
    request_id: string;
    timestamp: string;
    provider: string;
    connection: string;
    model: string;
    outputs: number;
    cost_usd: number | null;
    cost_source: string;
    status: string;
  }>;
  budget: {
    daily_limit_usd: number | null;
    monthly_limit_usd: number | null;
    enforce: boolean;
    daily_spent_usd: number;
    monthly_spent_usd: number;
    warning: boolean;
    exceeded: boolean;
  };
  balances?: Array<{
    connection: string;
    provider: string;
    status: string;
    remaining_usd: number | null;
    unit_label: string;
    detail: string;
  }>;
}

export interface PlanTicket {
  ticket_id: string;
  request_id: string;
  operation: string;
  provider: string;
  connection: string;
  model: string;
  mode: string;
  modality: string;
  prompt_preview: string;
  input_count: number;
  cost_estimate: {
    estimated_usd: number | null;
    source?: string;
    breakdown?: string;
  };
  expires_in_seconds: number;
}

export interface BootstrapData {
  version: string;
  product: string;
  repo_url: string;
  theme: "dark" | "light";
  csrf: string;
  base: string;
  provider_count: number;
  route_count: number;
  connections: Array<ConnectionItem>;
  recent_jobs: Array<JobItem>;
  recent_outputs: Array<LibraryItem>;
  usage_summary: UsageSummary;
  gflow: GflowStatus;
  managed_config: boolean;
}

export interface HelpData {
  product: string;
  version: string;
  repo_url: string;
  releases_url: string;
  issues_url: string;
  log_dir: string;
  wallets: Array<{ network: string; asset: string; address: string }>;
  diagnostics: Array<{ label: string; command: string }>;
}
