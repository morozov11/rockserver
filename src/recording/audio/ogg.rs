//! Ogg container parsing, Vorbis/Opus header validation, and standalone Ogg repacketization.

#[path = "ogg/demux.rs"]
mod demux;
#[path = "ogg/opus.rs"]
mod opus;
#[path = "ogg/page.rs"]
mod page;
#[path = "ogg/vorbis.rs"]
mod vorbis;
#[path = "ogg/vorbis_setup.rs"]
mod vorbis_setup;
#[path = "ogg/writer.rs"]
mod writer;

pub use demux::{
    MAX_OGG_HEADERS_BYTES, MAX_OGG_PACKET_BYTES, OggAudioPacket, OggCodec, OggDemuxer, OggHeaders,
};
pub use opus::{OPUS_SAMPLE_RATE, OpusInfo, opus_packet_samples, validate_opus_tags};
pub use page::{
    MAX_OGG_PAGE_BYTES, MAX_OGG_PAGE_SEGMENTS, OGG_FLAG_BOS, OGG_FLAG_CONTINUED, OGG_FLAG_EOS,
    OggPageInfo, inspect_page, ogg_page_crc, write_ogg_page,
};
pub use vorbis::{
    MAX_VORBIS_SAMPLE_RATE, MIN_VORBIS_SAMPLE_RATE, VorbisInfo, validate_vorbis_comment,
};
pub use writer::{
    DEFAULT_OGG_PAGE_FLUSH_MS, MAX_OGG_PAGE_FLUSH_MS, MAX_OGG_WRITER_PENDING_BYTES,
    MAX_OGG_WRITER_PENDING_PACKETS, MIN_OGG_PAGE_FLUSH_MS, OggTrackWriter, build_header_pages,
};
