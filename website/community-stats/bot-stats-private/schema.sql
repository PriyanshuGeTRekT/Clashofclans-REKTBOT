-- Import into the NEW bot_stats database only. Does not drop existing tables.
CREATE TABLE IF NOT EXISTS bs_installations (
  id VARCHAR(32) PRIMARY KEY,
  token_hash VARCHAR(64) NOT NULL,
  created_at DATETIME NOT NULL,
  last_seen DATETIME NULL,
  state VARCHAR(16) NOT NULL DEFAULT 'idle',
  version VARCHAR(32) NOT NULL DEFAULT ''
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE INDEX bs_last_seen ON bs_installations (last_seen, state);

CREATE TABLE IF NOT EXISTS bs_active_days (
  activity_day DATE NOT NULL,
  installation_id VARCHAR(32) NOT NULL,
  PRIMARY KEY (activity_day, installation_id),
  FOREIGN KEY (installation_id) REFERENCES bs_installations(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS bs_events (
  id VARCHAR(36) PRIMARY KEY,
  installation_id VARCHAR(32) NOT NULL,
  received_at DATETIME NOT NULL,
  FOREIGN KEY (installation_id) REFERENCES bs_installations(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
CREATE INDEX bs_event_received ON bs_events (received_at);

CREATE TABLE IF NOT EXISTS bs_daily_totals (
  activity_day DATE PRIMARY KEY,
  attacks BIGINT NOT NULL DEFAULT 0,
  gold BIGINT NOT NULL DEFAULT 0,
  elixir BIGINT NOT NULL DEFAULT 0,
  dark BIGINT NOT NULL DEFAULT 0,
  peak_online INT NOT NULL DEFAULT 0
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS bs_download_snapshots (
  snapshot_day DATE PRIMARY KEY,
  total BIGINT NOT NULL,
  updated_at DATETIME NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS bs_download_assets (
  asset_id BIGINT PRIMARY KEY,
  name VARCHAR(255) NOT NULL,
  max_downloads BIGINT NOT NULL DEFAULT 0,
  last_seen DATETIME NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS bs_rate_windows (
  rate_key VARCHAR(64) PRIMARY KEY,
  hits INT NOT NULL DEFAULT 0,
  expires_at DATETIME NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;

CREATE TABLE IF NOT EXISTS bs_cache (
  cache_key VARCHAR(64) PRIMARY KEY,
  body MEDIUMTEXT NOT NULL,
  expires_at DATETIME NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;
