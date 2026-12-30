use super::phase_e::{delegate_one, setup_phase_e_router};
use super::*;

#[tokio::test]
async fn watch_returns_not_found_for_unknown_session_task() {
    let temp = tempfile::tempdir().unwrap();
    let router = setup_phase_e_router(temp.path());
    let response = router
        .oneshot(
            Request::builder()
                .uri("/v1/session-tasks/no-such-id/watch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn watch_emits_rollup_and_terminates_on_completed_status() {
    let temp = tempfile::tempdir().unwrap();
    let st_id = delegate_one(
        setup_phase_e_router(temp.path()),
        "watch-parent",
        temp.path(),
    )
    .await;

    setup_phase_e_router(temp.path())
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/v1/session-tasks/{st_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"status":"completed"}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    let response = setup_phase_e_router(temp.path())
        .oneshot(
            Request::builder()
                .uri(format!("/v1/session-tasks/{st_id}/watch"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(CACHE_CONTROL).unwrap(),
        "no-cache, no-store, must-revalidate"
    );

    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("session-task") || text.contains("completed") || text.contains(&st_id),
        "watch response must contain task rollup; body: {text}"
    );
}

#[tokio::test]
async fn plan_10_delivery_watches_equal_time_and_recovers_lag() {
    for lag in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let id = delegate_one(setup_phase_e_router(temp.path()), "watch-task", temp.path()).await;
        let mut config = Config::default_for_tui();
        config.working_dir = temp.path().to_owned();
        let state = LocalApiState::new(config);
        let mut event = crate::app::facade_get_session_task(temp.path(), &id)
            .unwrap()
            .unwrap();
        let watch = super::super::http::build_router_with_state(state.clone())
            .oneshot(
                Request::builder()
                    .uri(format!("/v1/session-tasks/{id}/watch"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(watch.status(), StatusCode::OK);
        if lag {
            let saved = setup_phase_e_router(temp.path())
                .oneshot(
                    Request::builder()
                        .method("PATCH")
                        .uri(format!("/v1/session-tasks/{id}/status"))
                        .header(CONTENT_TYPE, "application/json")
                        .body(Body::from(r#"{"status":"completed"}"#))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert!(saved.status().is_success());
            event.id = "other-task".into();
            for _ in 0..130 {
                state.publish_session_task_rollup(event.clone());
            }
        } else {
            event.lifecycle_state = "completed".into();
            state.publish_session_task_rollup(event);
        }
        let bytes = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            to_bytes(watch.into_body(), 1 << 20),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            String::from_utf8(bytes.to_vec())
                .unwrap()
                .matches("completed")
                .count(),
            1
        );
    }
}
