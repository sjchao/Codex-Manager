CREATE TABLE IF NOT EXISTS aggregate_api_credentials (
  id TEXT PRIMARY KEY,
  aggregate_api_id TEXT NOT NULL REFERENCES aggregate_apis(id) ON DELETE CASCADE,
  sort INTEGER NOT NULL DEFAULT 0,
  secret_value TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_aggregate_api_credentials_api
  ON aggregate_api_credentials(aggregate_api_id, sort, created_at);
