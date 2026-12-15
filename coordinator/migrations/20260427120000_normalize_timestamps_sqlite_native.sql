-- Normalize persisted timestamps to SQLite-native UTC text: YYYY-MM-DD HH:MM:SS.
-- Canonical SQL "now": CURRENT_TIMESTAMP.
-- Rust-supplied timestamps must use the same SQLite-native UTC format (see DbUtcTimestamp).
--
-- NOTE: This truncates subsecond precision to whole seconds (matching CURRENT_TIMESTAMP).
-- Unparseable values are left unchanged (COALESCE fallback).
UPDATE client_stats
SET last_used = COALESCE(strftime('%Y-%m-%d %H:%M:%S', last_used), last_used)
WHERE last_used IS NOT NULL;

UPDATE host_stats
SET last_online = COALESCE(strftime('%Y-%m-%d %H:%M:%S', last_online), last_online);

UPDATE web_interface_leases
SET created_at = COALESCE(strftime('%Y-%m-%d %H:%M:%S', created_at), created_at)
WHERE created_at IS NOT NULL;

UPDATE client_leases
SET created_at = COALESCE(strftime('%Y-%m-%d %H:%M:%S', created_at), created_at)
WHERE created_at IS NOT NULL;

UPDATE push_subscriptions
SET created_at = COALESCE(strftime('%Y-%m-%d %H:%M:%S', created_at), created_at)
WHERE created_at IS NOT NULL;
