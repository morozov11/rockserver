# Synthetic recording fixtures

These small binary fixtures contain only the first two Ogg header pages of synthetic streams
generated with `ffmpeg` (`lavfi` sine tones, no real audio) on `alex-center` on 2026-12-25 during
Step 1/3 of the track-recording work:

- `vorbis_headers.ogg` (4306 bytes): pages 0-1 of `ogg_128_44_stereo.ogg` produced with
  `-c:a libvorbis -b:a 128k -ar 44100 -ac 2` (identification, comment, setup packets:
  30 / 63 / 4140 bytes).
- `opus_headers.ogg` (136 bytes): pages 0-1 of `opus_64_48_stereo.ogg` produced with
  `-c:a libopus -b:a 64k -ar 48000 -ac 2` (`OpusHead`, `OpusTags`: 19 / 61 bytes).

Unit tests parse these headers and build all audio packets/pages synthetically in code; no
download, real audio, network, ffmpeg, or large binaries are needed during `cargo test`.
