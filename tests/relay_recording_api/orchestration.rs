//! Mid-track invalid-title and verified-start failure behavior for relay recording.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{
    http::{RecordingBridgeHub, RecordingStartSpec},
    metrics::{RECORDING_DISCARDED, RECORDING_ERRORS},
    recording::{OutputFormat, SourceCodec, StorageMode},
};
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};

#[tokio::test]
async fn invalid_empty_title_mid_track_discards_active_recording() {
    let clean = mp3_stream(200_000);
    let metaint = 4096;
    let blocks = clean.len() / metaint;
    let mut titles = vec!["Active - Song".to_owned(); blocks];
    titles[0] = "Baseline - Start".to_owned();
    titles[1..=8].fill("Active - Song".to_owned());
    titles[9].clear();
    for title in &mut titles[10..] {
        *title = "After - Song".to_owned();
    }
    let body = icy_interleave(&clean, metaint, &titles);
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let app = base_builder(
        url,
        bridge_store,
        store.clone(),
        RecordingBridgeHub::default(),
    )
    .build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "invalid_title")
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "invalid_title")
    );
    upstream.abort();
}

fn baseline_and_track_titles(blocks: usize) -> Vec<String> {
    (0..blocks)
        .map(|index| {
            if index == 0 {
                "Baseline - Lifecycle".to_owned()
            } else {
                "Track - Lifecycle".to_owned()
            }
        })
        .collect()
}

fn split_after_blocks(clean: &[u8], metaint: usize, titles: &[String], blocks: usize) -> usize {
    let mut first = Vec::new();
    for index in 0..blocks {
        first.extend_from_slice(&clean[index * metaint..(index + 1) * metaint]);
        first.extend_from_slice(&icy_block(&titles[index]));
    }
    first.len()
}

#[tokio::test]
async fn start_failure_bridge_offline_is_bounded_and_does_not_break_audio() {
    let metaint = 4096;
    let clean = mp3_stream(80_000);
    let titles = baseline_and_track_titles(clean.len() / metaint);
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let split = split_after_blocks(&clean, metaint, &titles, 2);
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n";
    let (url, gate, upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let builder = base_builder(url, bridge_store, store.clone(), hub.clone())
        .with_recording_settings_poll_interval(Duration::from_secs(30));
    let (builder, listening) = attach_listening(builder);
    let app = builder.build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| (listening.observations().len() >= 2).then_some(())).await;
    assert!(hub.disconnect_owner(owner()));
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| {
        metric_has_labels(
            &RECORDING_ERRORS,
            &[
                ("stage", "start"),
                ("reason", "bridge_offline"),
                ("remote_code", "none"),
            ],
        )
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.starts.is_empty());
    upstream.abort();
}

#[tokio::test]
async fn start_failure_recording_disabled_is_bounded_and_does_not_break_audio() {
    let metaint = 4096;
    let clean = mp3_stream(80_000);
    let titles = baseline_and_track_titles(clean.len() / metaint);
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let split = split_after_blocks(&clean, metaint, &titles, 2);
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n";
    let (url, gate, upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let builder = base_builder(url, bridge_store, store.clone(), hub)
        .with_recording_settings_poll_interval(Duration::from_secs(30));
    let (builder, listening) = attach_listening(builder);
    let app = builder.build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| (listening.observations().len() >= 2).then_some(())).await;
    assert!(
        store
            .set_record_tracks_enabled(owner(), false)
            .await
            .unwrap()
    );
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| {
        metric_has_labels(
            &RECORDING_ERRORS,
            &[
                ("stage", "start"),
                ("reason", "recording_disabled"),
                ("remote_code", "none"),
            ],
        )
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.starts.is_empty());
    upstream.abort();
}

#[tokio::test]
async fn start_failure_too_many_recordings_is_bounded_and_sends_no_relay_start() {
    let clean = mp3_stream(40_000);
    let body = standard_stream(&clean, 2048, "TooMany - Track", "TooMany - Next");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 2048\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub.clone()).build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let mut pending = Vec::new();
    for index in 0..8 {
        let spec = RecordingStartSpec {
            recording_id: Uuid::new_v4(),
            relative_path: format!("recordings/station/dummy-{index}.mp3"),
            storage_mode: StorageMode::Passthrough,
            source_codec: SourceCodec::Mp3,
            output_format: OutputFormat::Mp3,
            bitrate_bps: 128_000,
            started_at: OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(1_700_000_000),
        };
        pending.push(
            hub.start_recording(owner(), spec)
                .expect("dummy pending recording starts"),
        );
    }
    wait_for(|| (bridge.log.lock().unwrap().starts.len() == 8).then_some(())).await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    wait_for(|| {
        metric_has_labels(
            &RECORDING_ERRORS,
            &[
                ("stage", "start"),
                ("reason", "too_many_recordings"),
                ("remote_code", "none"),
            ],
        )
        .then_some(())
    })
    .await;
    wait_for(|| {
        (metric_sum(&RECORDING_DISCARDED, "reason", "too_many_recordings") > 0).then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert_eq!(
        log.starts.len(),
        8,
        "only the dummy pending starts were sent"
    );
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    drop(pending);
    upstream.abort();
}
