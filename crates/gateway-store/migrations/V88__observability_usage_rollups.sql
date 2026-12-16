-- Pre-aggregated watermarked rollups for admin observability and profile views.

CREATE TABLE IF NOT EXISTS observability_rollup_watermarks (
  rollup_name TEXT PRIMARY KEY,
  watermark_epoch_s INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS harness_usage_hourly_rollups (
  bucket_start INTEGER NOT NULL,
  agent_harness_key TEXT NOT NULL,
  min_agent_harness_label TEXT NOT NULL,
  request_count INTEGER NOT NULL,
  prompt_tokens_count INTEGER NOT NULL,
  prompt_tokens_sum INTEGER NOT NULL,
  completion_tokens_count INTEGER NOT NULL,
  completion_tokens_sum INTEGER NOT NULL,
  total_tokens_count INTEGER NOT NULL,
  total_tokens_sum INTEGER NOT NULL,
  PRIMARY KEY (bucket_start, agent_harness_key)
);

CREATE TABLE IF NOT EXISTS usage_hourly_owner_rollups (
  bucket_start INTEGER NOT NULL,
  owner_kind TEXT NOT NULL,
  owner_id TEXT NOT NULL,
  request_count INTEGER NOT NULL,
  priced_cost_nanos INTEGER NOT NULL,
  priced_request_count INTEGER NOT NULL,
  unpriced_request_count INTEGER NOT NULL,
  usage_missing_request_count INTEGER NOT NULL,
  prompt_tokens INTEGER NOT NULL,
  completion_tokens INTEGER NOT NULL,
  uncached_input_tokens INTEGER NOT NULL,
  cache_read_tokens INTEGER NOT NULL,
  cache_write_tokens INTEGER NOT NULL,
  incomplete_cache_rows INTEGER NOT NULL,
  PRIMARY KEY (bucket_start, owner_kind, owner_id)
);

CREATE INDEX IF NOT EXISTS usage_hourly_owner_rollups_owner_idx
  ON usage_hourly_owner_rollups (owner_kind, owner_id, bucket_start);

CREATE TABLE IF NOT EXISTS usage_hourly_model_rollups (
  bucket_start INTEGER NOT NULL,
  owner_kind TEXT NOT NULL,
  model_id TEXT NOT NULL,
  upstream_model TEXT NOT NULL,
  request_count INTEGER NOT NULL,
  priced_cost_nanos INTEGER NOT NULL,
  priced_request_count INTEGER NOT NULL,
  unpriced_request_count INTEGER NOT NULL,
  usage_missing_request_count INTEGER NOT NULL,
  prompt_tokens INTEGER NOT NULL,
  completion_tokens INTEGER NOT NULL,
  uncached_input_tokens INTEGER NOT NULL,
  cache_read_tokens INTEGER NOT NULL,
  cache_write_tokens INTEGER NOT NULL,
  incomplete_cache_rows INTEGER NOT NULL,
  PRIMARY KEY (bucket_start, owner_kind, model_id, upstream_model)
);

CREATE TABLE IF NOT EXISTS usage_daily_rollups (
  day_start INTEGER NOT NULL,
  owner_kind TEXT NOT NULL,
  owner_id TEXT NOT NULL,
  model_id TEXT NOT NULL,
  upstream_model TEXT NOT NULL,
  request_count INTEGER NOT NULL,
  priced_cost_nanos INTEGER NOT NULL,
  priced_request_count INTEGER NOT NULL,
  unpriced_request_count INTEGER NOT NULL,
  usage_missing_request_count INTEGER NOT NULL,
  prompt_tokens INTEGER NOT NULL,
  completion_tokens INTEGER NOT NULL,
  uncached_input_tokens INTEGER NOT NULL,
  cache_read_tokens INTEGER NOT NULL,
  cache_write_tokens INTEGER NOT NULL,
  incomplete_cache_rows INTEGER NOT NULL,
  PRIMARY KEY (day_start, owner_kind, owner_id, model_id, upstream_model)
);

CREATE INDEX IF NOT EXISTS usage_daily_rollups_owner_day_idx
  ON usage_daily_rollups (owner_kind, owner_id, day_start);

CREATE TABLE IF NOT EXISTS user_harness_daily_rollups (
  day_start INTEGER NOT NULL,
  user_id TEXT NOT NULL,
  agent_harness_key TEXT NOT NULL,
  min_agent_harness_label TEXT NOT NULL,
  request_count INTEGER NOT NULL,
  total_tokens INTEGER NOT NULL,
  referenced_mcp_server_count_sum INTEGER NOT NULL,
  referenced_mcp_server_count_non_null INTEGER NOT NULL,
  exposed_tool_count_sum INTEGER NOT NULL,
  exposed_tool_count_non_null INTEGER NOT NULL,
  invoked_tool_count_sum INTEGER NOT NULL,
  invoked_tool_count_non_null INTEGER NOT NULL,
  filtered_tool_count_sum INTEGER NOT NULL,
  filtered_tool_count_non_null INTEGER NOT NULL,
  PRIMARY KEY (day_start, user_id, agent_harness_key)
);

CREATE INDEX IF NOT EXISTS user_harness_daily_rollups_user_day_idx
  ON user_harness_daily_rollups (user_id, day_start);
