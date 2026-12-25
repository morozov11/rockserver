-- Owner opt-in track recording setting and finalized recording metadata.
-- Audio bytes are never stored by RockServer; rows describe files committed to the owner's
-- Home Assistant media library. Stations are intentionally not referenced by a foreign key so
-- catalog retention never erases recording metadata; account deletion cascades recordings.
ALTER TABLE home_assistant_integrations
    ADD COLUMN record_tracks boolean NOT NULL DEFAULT false;

CREATE TABLE track_recordings (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    station_id varchar(256) NOT NULL,
    raw_title text NOT NULL,
    artist text,
    title text,
    storage_mode text NOT NULL,
    source_codec text NOT NULL,
    output_format text NOT NULL,
    bitrate_bps integer NOT NULL,
    started_at timestamptz NOT NULL,
    ended_at timestamptz NOT NULL,
    duration_ms integer NOT NULL,
    byte_size bigint NOT NULL,
    sha256 bytea NOT NULL,
    relative_path text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (
        char_length(raw_title) BETWEEN 1 AND 512
        AND raw_title !~ '[[:cntrl:]]'
    ),
    CHECK (storage_mode IN ('passthrough', 'ogg_transcode')),
    CHECK (source_codec IN ('mp3', 'aac', 'vorbis', 'opus')),
    CHECK (output_format IN ('mp3', 'aac')),
    CHECK (bitrate_bps > 0),
    CHECK (ended_at >= started_at),
    CHECK (duration_ms > 0),
    CHECK (byte_size > 0),
    CHECK (octet_length(sha256) = 32),
    CHECK (
        char_length(relative_path) BETWEEN 1 AND 512
        AND relative_path !~ '[[:cntrl:]]'
        AND (
            (output_format = 'mp3' AND right(relative_path, 4) = '.mp3')
            OR (output_format = 'aac' AND right(relative_path, 4) = '.aac')
        )
    ),
    CHECK (
        (
            storage_mode = 'passthrough'
            AND source_codec IN ('mp3', 'aac')
            AND output_format = source_codec
        )
        OR (
            storage_mode = 'ogg_transcode'
            AND source_codec IN ('vorbis', 'opus')
            AND output_format = 'mp3'
            AND bitrate_bps = 192000
        )
    )
);

CREATE INDEX track_recordings_user_started_idx
    ON track_recordings (user_id, started_at DESC, id DESC);
