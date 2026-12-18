//! Device voice search tests: ranked results, filters, and empty matches.

use rockserver::http::DEFAULT_VOICE_COMMAND_TIMEOUT;

use super::common::*;

#[tokio::test]
async fn device_voice_search_returns_the_ranked_list_for_device_autoplay() {
    let harness = Harness::new("play rock", stations(3), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let frame = harness.run_direct_result().await;
    assert_eq!(frame["type"], "result");
    assert_eq!(frame["intent"], "play_radio");
    assert_eq!(frame["transcript"], "play rock");
    assert_eq!(frame["selected_station"]["id"], "station-1");
    assert_eq!(frame["stations"].as_array().unwrap().len(), 3);
    assert!(frame.get("status").is_none());
    // The server dispatches nothing for search: the device plays the first
    // entry itself through the same station.play_station path as a catalog tap.
    assert!(
        harness
            .target_messages
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .try_recv()
            .is_err()
    );
    assert!(harness.store.commands.lock().unwrap().is_empty());
}

#[tokio::test]
async fn device_voice_search_uses_classified_filters() {
    let harness = Harness::new("play deep rock", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let frame = harness.run_direct_result().await;
    assert_eq!(frame["intent"], "play_radio");
    assert_eq!(frame["normalized_query"]["action"], "play");
    assert_eq!(
        frame["normalized_query"]["tags"],
        serde_json::json!(["jazz"])
    );
    assert_eq!(frame["normalized_query"]["language"], "de");
    assert_eq!(frame["normalized_query"]["country_code"], "DE");
}

#[tokio::test]
async fn device_voice_search_reports_nothing_found_without_side_effects() {
    let harness = Harness::new("play rock", Vec::new(), DEFAULT_VOICE_COMMAND_TIMEOUT);
    assert_eq!(harness.run_error().await, "station_not_found");
    assert!(harness.store.commands.lock().unwrap().is_empty());
}

#[tokio::test]
async fn equal_top_scores_no_longer_block_the_device_search() {
    // The device shows the ranked list and plays the first entry itself, so a
    // top-2 score tie is no longer a clarification: it is a normal result.
    let harness = Harness::new("play rock", stations(2), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let frame = harness.run_direct_result().await;
    assert_eq!(frame["intent"], "play_radio");
    assert_eq!(frame["stations"].as_array().unwrap().len(), 2);
    assert_eq!(frame["selected_station"]["id"], "station-1");
}
