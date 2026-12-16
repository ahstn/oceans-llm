SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '60s';

-- Pre-aggregated watermarked rollups for admin observability and profile views.
-- A background worker folds closed hours/days asynchronously (zero write amplification
-- on request_logs / usage_cost_events), and read paths union closed rollup buckets with
-- the bounded live tail so queries stay sub-second with exact parity.

CREATE TABLE IF NOT EXISTS observability_rollup_watermarks (
  rollup_name TEXT PRIMARY KEY,
  watermark_epoch_s BIGINT NOT NULL,
  updated_at BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS harness_usage_hourly_rollups (
  bucket_start BIGINT NOT NULL,
  agent_harness_key TEXT NOT NULL,
  min_agent_harness_label TEXT NOT NULL,
  request_count BIGINT NOT NULL,
  prompt_tokens_count BIGINT NOT NULL,
  prompt_tokens_sum BIGINT NOT NULL,
  completion_tokens_count BIGINT NOT NULL,
  completion_tokens_sum BIGINT NOT NULL,
  total_tokens_count BIGINT NOT NULL,
  total_tokens_sum BIGINT NOT NULL,
  PRIMARY KEY (bucket_start, agent_harness_key)
);

CREATE TABLE IF NOT EXISTS usage_hourly_owner_rollups (
  bucket_start BIGINT NOT NULL,
  owner_kind TEXT NOT NULL,
  owner_id TEXT NOT NULL,
  request_count BIGINT NOT NULL,
  priced_cost_nanos BIGINT NOT NULL,
  priced_request_count BIGINT NOT NULL,
  unpriced_request_count BIGINT NOT NULL,
  usage_missing_request_count BIGINT NOT NULL,
  prompt_tokens BIGINT NOT NULL,
  completion_tokens BIGINT NOT NULL,
  uncached_input_tokens BIGINT NOT NULL,
  cache_read_tokens BIGINT NOT NULL,
  cache_write_tokens BIGINT NOT NULL,
  incomplete_cache_rows BIGINT NOT NULL,
  PRIMARY KEY (bucket_start, owner_kind, owner_id)
);

CREATE INDEX IF NOT EXISTS usage_hourly_owner_rollups_owner_idx
  ON usage_hourly_owner_rollups (owner_kind, owner_id, bucket_start);

CREATE TABLE IF NOT EXISTS usage_hourly_model_rollups (
  bucket_start BIGINT NOT NULL,
  owner_kind TEXT NOT NULL,
  model_id TEXT NOT NULL,
  upstream_model TEXT NOT NULL,
  request_count BIGINT NOT NULL,
  priced_cost_nanos BIGINT NOT NULL,
  priced_request_count BIGINT NOT NULL,
  unpriced_request_count BIGINT NOT NULL,
  usage_missing_request_count BIGINT NOT NULL,
  prompt_tokens BIGINT NOT NULL,
  completion_tokens BIGINT NOT NULL,
  uncached_input_tokens BIGINT NOT NULL,
  cache_read_tokens BIGINT NOT NULL,
  cache_write_tokens BIGINT NOT NULL,
  incomplete_cache_rows BIGINT NOT NULL,
  PRIMARY KEY (bucket_start, owner_kind, model_id, upstream_model)
);

CREATE TABLE IF NOT EXISTS usage_daily_rollups (
  day_start BIGINT NOT NULL,
  owner_kind TEXT NOT NULL,
  owner_id TEXT NOT NULL,
  model_id TEXT NOT NULL,
  upstream_model TEXT NOT NULL,
  request_count BIGINT NOT NULL,
  priced_cost_nanos BIGINT NOT NULL,
  priced_request_count BIGINT NOT NULL,
  unpriced_request_count BIGINT NOT NULL,
  usage_missing_request_count BIGINT NOT NULL,
  prompt_tokens BIGINT NOT NULL,
  completion_tokens BIGINT NOT NULL,
  uncached_input_tokens BIGINT NOT NULL,
  cache_read_tokens BIGINT NOT NULL,
  cache_write_tokens BIGINT NOT NULL,
  incomplete_cache_rows BIGINT NOT NULL,
  PRIMARY KEY (day_start, owner_kind, owner_id, model_id, upstream_model)
);

CREATE INDEX IF NOT EXISTS usage_daily_rollups_owner_day_idx
  ON usage_daily_rollups (owner_kind, owner_id, day_start);

CREATE TABLE IF NOT EXISTS user_harness_daily_rollups (
  day_start BIGINT NOT NULL,
  user_id TEXT NOT NULL,
  agent_harness_key TEXT NOT NULL,
  min_agent_harness_label TEXT NOT NULL,
  request_count BIGINT NOT NULL,
  total_tokens BIGINT NOT NULL,
  referenced_mcp_server_count_sum BIGINT NOT NULL,
  referenced_mcp_server_count_non_null BIGINT NOT NULL,
  exposed_tool_count_sum BIGINT NOT NULL,
  exposed_tool_count_non_null BIGINT NOT NULL,
  invoked_tool_count_sum BIGINT NOT NULL,
  invoked_tool_count_non_null BIGINT NOT NULL,
  filtered_tool_count_sum BIGINT NOT NULL,
  filtered_tool_count_non_null BIGINT NOT NULL,
  PRIMARY KEY (day_start, user_id, agent_harness_key)
);

CREATE INDEX IF NOT EXISTS user_harness_daily_rollups_user_day_idx
  ON user_harness_daily_rollups (user_id, day_start);
