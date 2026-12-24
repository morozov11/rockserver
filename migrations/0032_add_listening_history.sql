-- Relay listening history: authenticated audio sessions and observed ICY StreamTitle intervals.
-- Stations are intentionally not referenced by a foreign key so catalog retention never erases
-- listening history; account and device deletions retain their documented cascade/SET NULL rules.
CREATE TABLE relay_listening_sessions (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    device_id uuid REFERENCES devices(id) ON DELETE SET NULL,
    station_id varchar(256) NOT NULL,
    started_at timestamptz NOT NULL,
    last_activity_at timestamptz NOT NULL,
    ended_at timestamptz,
    end_reason text,
    CHECK (last_activity_at >= started_at),
    CHECK (ended_at IS NULL OR ended_at >= started_at),
    CHECK (ended_at IS NULL OR ended_at >= last_activity_at),
    CHECK (
        (ended_at IS NULL AND end_reason IS NULL)
        OR (ended_at IS NOT NULL AND end_reason IS NOT NULL)
    ),
    CHECK (
        end_reason IS NULL
        OR end_reason IN ('disconnected', 'upstream_error', 'lifetime_limit', 'server_interrupted')
    )
);

CREATE INDEX relay_listening_sessions_user_started_idx
    ON relay_listening_sessions (user_id, started_at DESC);

CREATE INDEX relay_listening_sessions_station_started_idx
    ON relay_listening_sessions (station_id, started_at DESC);

CREATE INDEX relay_listening_sessions_active_idx
    ON relay_listening_sessions (last_activity_at)
    WHERE ended_at IS NULL;

CREATE TABLE listening_track_observations (
    id uuid PRIMARY KEY,
    listening_session_id uuid NOT NULL REFERENCES relay_listening_sessions(id) ON DELETE CASCADE,
    observed_from timestamptz NOT NULL,
    observed_until timestamptz,
    raw_title text NOT NULL,
    artist text,
    title text,
    CHECK (char_length(raw_title) BETWEEN 1 AND 512),
    CHECK (observed_until IS NULL OR observed_until >= observed_from)
);

CREATE INDEX listening_track_observations_session_observed_idx
    ON listening_track_observations (listening_session_id, observed_from);

CREATE UNIQUE INDEX listening_track_observations_one_open_idx
    ON listening_track_observations (listening_session_id)
    WHERE observed_until IS NULL;
