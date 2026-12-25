//! Unit tests for the TrackRecorder lifecycle with Ogg Vorbis/Opus transcode streams.

use uuid::Uuid;

use super::audio::{OGG_FLAG_BOS, OGG_FLAG_EOS, OggPageInfo, inspect_page};
use super::*;
use crate::recording::fixtures::{
    OPUS_HEADERS, SequentialIds, VORBIS_HEADERS, ogg_page, opus_audio_packet, ts,
    vorbis_audio_packet,
};

pub(super) struct Session {
    pub(super) recorder: TrackRecorder,
    pub(super) events: Vec<RecordingEvent>,
}

impl Session {
    pub(super) fn new(ogg_transcode: bool, min_duration_ms: i32) -> Self {
        let config = RecorderConfig::new("ogg-station", ogg_transcode)
            .with_id_generator(SequentialIds::new(40))
            .with_min_duration_ms(min_duration_ms);
        Self {
            recorder: TrackRecorder::new(config),
            events: Vec::new(),
        }
    }

    pub(super) fn audio(&mut self, bytes: &[u8]) {
        self.recorder.handle_audio(bytes, &mut self.events);
    }

    pub(super) fn title(&mut self, title: &str, at: i64) {
        self.recorder.handle_title(title, ts(at), &mut self.events);
    }

    pub(super) fn finish(&mut self, at: i64) {
        self.recorder.finish(ts(at), &mut self.events);
    }

    pub(super) fn starts(&self) -> Vec<&RecordingStart> {
        self.events
            .iter()
            .filter_map(|event| match event {
                RecordingEvent::Start(start) => Some(start),
                _ => None,
            })
            .collect()
    }

    pub(super) fn finishes(&self) -> Vec<&RecordingFinish> {
        self.events
            .iter()
            .filter_map(|event| match event {
                RecordingEvent::Finish(finish) => Some(finish),
                _ => None,
            })
            .collect()
    }

    pub(super) fn chunks_for(&self, id: Uuid) -> Vec<u8> {
        let mut bytes = Vec::new();
        for event in &self.events {
            if let RecordingEvent::Chunk {
                recording_id,
                bytes: chunk,
            } = event
            {
                assert!(chunk.len() <= MAX_CHUNK_BYTES);
                if *recording_id == id {
                    bytes.extend_from_slice(chunk);
                }
            }
        }
        bytes
    }
}

pub(super) struct BuiltStream {
    pub(super) bytes: Vec<u8>,
    pub(super) packet_starts: Vec<u64>,
    pub(super) page_ends: Vec<u64>,
    pub(super) serial: u32,
}

pub(super) fn build_stream(headers: &[u8], packets: &[Vec<u8>], per_page: usize) -> BuiltStream {
    let first = inspect_page(headers).unwrap().unwrap();
    let serial = first.serial;
    let header_len = first.len + inspect_page(&headers[first.len..]).unwrap().unwrap().len;
    assert_eq!(header_len, headers.len());
    let mut bytes = headers.to_vec();
    let mut packet_starts = Vec::new();
    let mut page_ends = Vec::new();
    for (sequence, page_packets) in (2u32..).zip(packets.chunks(per_page)) {
        let segment_count: usize = page_packets
            .iter()
            .map(|packet| packet.len() / 255 + 1)
            .sum();
        assert!(segment_count <= 255);
        let payload_start = bytes.len() as u64 + 27 + segment_count as u64;
        let mut cursor = payload_start;
        for packet in page_packets {
            packet_starts.push(cursor);
            cursor += packet.len() as u64;
        }
        let refs: Vec<&[u8]> = page_packets.iter().map(Vec::as_slice).collect();
        let page = ogg_page(serial, sequence, 0, i64::from(sequence) * 1000, &refs);
        bytes.extend_from_slice(&page);
        page_ends.push(bytes.len() as u64);
    }
    BuiltStream {
        bytes,
        packet_starts,
        page_ends,
        serial,
    }
}

pub(super) fn parse_pages(bytes: &[u8]) -> Vec<OggPageInfo> {
    let mut pages = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        let info = inspect_page(&bytes[offset..])
            .expect("valid page CRC")
            .expect("complete page");
        pages.push(info);
        offset += info.len;
    }
    assert_eq!(offset, bytes.len());
    pages
}

pub(super) fn parse_packets(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut current = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        let info = inspect_page(&bytes[offset..]).unwrap().unwrap();
        let page_end = offset + info.len;
        let header_end = offset + 27 + usize::from(info.segment_count);
        let payload = &bytes[header_end..page_end];
        let segments = &bytes[offset + 27..header_end];
        let mut pos = 0usize;
        for &segment in segments {
            let len = usize::from(segment);
            current.extend_from_slice(&payload[pos..pos + len]);
            pos += len;
            if len < 255 {
                packets.push(std::mem::take(&mut current));
            }
        }
        offset = page_end;
    }
    assert!(current.is_empty());
    packets
}

#[test]
fn vorbis_capability_missing_and_missing_headers_do_not_start() {
    let mut unavailable = Session::new(false, 100);
    unavailable.title("Baseline", 1);
    unavailable.title("Track", 2);
    unavailable.audio(VORBIS_HEADERS);
    unavailable.finish(3);
    assert!(unavailable.starts().is_empty());
    assert!(unavailable.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::TranscoderUnavailable
        }
    )));

    let first_page_len = inspect_page(VORBIS_HEADERS).unwrap().unwrap().len;
    let mut missing = Session::new(true, 100);
    missing.title("Baseline", 1);
    missing.title("Track", 2);
    missing.audio(&VORBIS_HEADERS[first_page_len..]);
    missing.finish(3);
    assert!(missing.starts().is_empty());
    assert!(missing.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::OggHeadersMissing
        }
    )));

    let mut missing_without_capability = Session::new(false, 100);
    missing_without_capability.title("Baseline", 1);
    missing_without_capability.title("Track", 2);
    missing_without_capability.audio(&VORBIS_HEADERS[first_page_len..]);
    missing_without_capability.finish(3);
    assert!(missing_without_capability.starts().is_empty());
    assert!(
        !missing_without_capability
            .events
            .iter()
            .any(|event| matches!(event, RecordingEvent::Chunk { .. }))
    );
    assert!(
        missing_without_capability
            .events
            .iter()
            .any(|event| matches!(
                event,
                RecordingEvent::Discard {
                    recording_id: None,
                    reason: DiscardReason::TranscoderUnavailable
                }
            ))
    );
}

#[test]
fn vorbis_finish_emits_valid_standalone_ogg_and_last_track_is_discarded() {
    let packets: Vec<Vec<u8>> = (0..300)
        .map(|index| vorbis_audio_packet(0, 1, 40 + index % 3))
        .collect();
    let stream = build_stream(VORBIS_HEADERS, &packets, 10);
    assert_eq!(stream.packet_starts.len(), 300);
    let mut session = Session::new(true, 100);
    let prefix_end = stream.page_ends[4] as usize; // 50 packets
    session.audio(&stream.bytes[..prefix_end]);
    session.title("Baseline", 1);
    session.title("Track One", 2);
    let track_one_end = stream.page_ends[12] as usize; // 80 more packets
    session.audio(&stream.bytes[prefix_end..track_one_end]);
    session.title("Next", 3);
    assert_eq!(session.starts().len(), 1);
    let start = session.starts()[0].clone();
    assert_eq!(start.raw_title, "Track One");
    assert_eq!(start.storage_mode, StorageMode::OggTranscode);
    assert_eq!(start.source_codec, SourceCodec::Vorbis);
    assert_eq!(start.output_format, OutputFormat::Mp3);
    assert_eq!(start.bitrate_bps, OGG_TRANSCODE_BITRATE_BPS);
    assert!(start.relative_path.ends_with(".mp3"));
    assert!(validate_relative_path(&start.relative_path, OutputFormat::Mp3).is_ok());
    assert_eq!(session.finishes().len(), 1);
    let finish = session.finishes()[0].clone();
    assert_eq!(finish.recording_id, start.recording_id);
    assert_eq!(finish.duration_ms, None);
    assert_eq!(finish.expected_byte_size, None);
    assert_eq!(finish.expected_sha256, None);
    assert_eq!(finish.bitrate_bps, OGG_TRANSCODE_BITRATE_BPS);
    assert_eq!(finish.source_duration_ms, 229);

    let standalone = session.chunks_for(start.recording_id);
    let pages = parse_pages(&standalone);
    assert!(pages.len() >= 3);
    assert_eq!(pages[0].sequence, 0);
    assert_eq!(pages[0].flags & OGG_FLAG_BOS, OGG_FLAG_BOS);
    assert_eq!(pages[0].granule_position, 0);
    assert_eq!(pages[1].sequence, 1);
    assert_eq!(pages[1].granule_position, 0);
    for (index, pair) in pages.windows(2).enumerate() {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1);
        assert_eq!(
            pair[0].flags & OGG_FLAG_EOS,
            0,
            "page {index} must not be EOS"
        );
    }
    let last = pages.last().unwrap();
    assert_eq!(last.flags & OGG_FLAG_EOS, OGG_FLAG_EOS);
    assert_eq!(last.granule_position, 10112);
    let out_packets = parse_packets(&standalone);
    let out_audio = &out_packets[3..];
    assert_eq!(out_audio.len(), 80);
    assert_eq!(out_audio, &packets[50..130]);

    let next_packets_start = track_one_end;
    let next_packets_end = stream.page_ends[14] as usize;
    session.audio(&stream.bytes[next_packets_start..next_packets_end]);
    let next_id = session.starts()[1].recording_id;
    session.finish(4);
    assert_eq!(session.finishes().len(), 1);
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::SessionEnded
        } if *id == next_id
    )));
    let next_bytes = session.chunks_for(next_id);
    if !next_bytes.is_empty() {
        assert!(
            parse_pages(&next_bytes)
                .iter()
                .all(|page| page.flags & OGG_FLAG_EOS == 0)
        );
    }
}

#[test]
fn vorbis_boundary_inside_packet_assigns_crossing_packet_to_old_track() {
    let packets: Vec<Vec<u8>> = (0..100)
        .map(|index| vorbis_audio_packet(0, 1, 40 + index % 2))
        .collect();
    let stream = build_stream(VORBIS_HEADERS, &packets, 5);
    let boundary_one = stream.packet_starts[3] + 10;
    let boundary_two = stream.packet_starts[12] + 15;
    let mut session = Session::new(true, 20);
    session.title("Baseline", 1);
    session.audio(&stream.bytes[..boundary_one as usize]);
    session.title("Track One", 2);
    session.audio(&stream.bytes[boundary_one as usize..boundary_two as usize]);
    session.title("Track Two", 3);
    session.audio(&stream.bytes[boundary_two as usize..]);
    session.finish(4);

    assert_eq!(session.finishes().len(), 1);
    let finish = session.finishes()[0].clone();
    assert_eq!(finish.source_duration_ms, 23);
    assert_eq!(session.starts()[0].raw_title, "Track One");
    let standalone = session.chunks_for(finish.recording_id);
    let pages = parse_pages(&standalone);
    assert_eq!(pages.last().unwrap().flags & OGG_FLAG_EOS, OGG_FLAG_EOS);
    let out_packets = parse_packets(&standalone);
    assert_eq!(&out_packets[3..], &packets[4..=12]);
    let track_two_id = session.starts()[1].recording_id;
    let track_two_pages = session.chunks_for(track_two_id);
    if !track_two_pages.is_empty() {
        assert!(
            parse_pages(&track_two_pages)
                .iter()
                .all(|page| page.flags & OGG_FLAG_EOS == 0)
        );
    }
}

#[test]
fn opus_boundary_mid_packet_finish_has_relative_granule_with_pre_skip() {
    let packets: Vec<Vec<u8>> = (0..100).map(|_| opus_audio_packet(31, 0, 20)).collect();
    let stream = build_stream(OPUS_HEADERS, &packets, 5);
    let boundary_one = stream.packet_starts[3] + 5;
    let boundary_two = stream.packet_starts[10] + 7;
    let mut session = Session::new(true, 100);
    session.title("Baseline", 1);
    session.audio(&stream.bytes[..boundary_one as usize]);
    session.title("Track One", 2);
    session.audio(&stream.bytes[boundary_one as usize..boundary_two as usize]);
    session.title("Track Two", 3);
    session.audio(&stream.bytes[boundary_two as usize..]);
    session.finish(4);

    assert_eq!(session.finishes().len(), 1);
    let finish = session.finishes()[0].clone();
    assert_eq!(finish.source_duration_ms, 140);
    assert_eq!(session.starts()[0].source_codec, SourceCodec::Opus);
    let standalone = session.chunks_for(finish.recording_id);
    let pages = parse_pages(&standalone);
    let last = pages.last().unwrap();
    assert_eq!(last.flags & OGG_FLAG_EOS, OGG_FLAG_EOS);
    assert_eq!(last.granule_position, 312 + 7 * 960);
    let out_packets = parse_packets(&standalone);
    assert_eq!(out_packets[0], parse_packets(OPUS_HEADERS)[0]);
    assert_eq!(out_packets[1], parse_packets(OPUS_HEADERS)[1]);
    assert_eq!(&out_packets[2..], &packets[4..=10]);
}

#[test]
fn opus_unsupported_toc_codes_stop_or_discard_with_reason() {
    let mut codec_stream = OPUS_HEADERS.to_vec();
    let serial = inspect_page(OPUS_HEADERS).unwrap().unwrap().serial;
    let bad_packet = opus_audio_packet(28, 2, 10);
    let page = ogg_page(serial, 2, 0, 960, &[&bad_packet]);
    codec_stream.extend_from_slice(&page);
    let mut session = Session::new(true, 100);
    session.title("Baseline", 1);
    session.title("Track", 2);
    session.audio(&codec_stream);
    assert!(session.starts().is_empty());
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            reason: DiscardReason::UnsupportedOpusPacket,
            ..
        }
    )));

    let mut active = Session::new(true, 100);
    active.title("Baseline", 1);
    active.title("Track", 2);
    let good_packet = opus_audio_packet(31, 0, 20);
    let mut good_stream = OPUS_HEADERS.to_vec();
    good_stream.extend_from_slice(&ogg_page(serial, 2, 0, 960, &[&good_packet]));
    active.audio(&good_stream);
    let active_id = active.starts()[0].recording_id;
    let bad_page = ogg_page(serial, 3, 0, 960, &[&bad_packet]);
    active.audio(&bad_page);
    assert!(active.finishes().is_empty());
    assert!(active.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::UnsupportedOpusPacket
        } if *id == active_id
    )));
}
