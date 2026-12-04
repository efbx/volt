use std::time::Duration;

use tokio::time::Instant;

use super::mock_server::{MockServer, Reply};
use crate::middleware::RateGate;
use crate::retry::RetryPolicy;
use crate::{Client, StatusCode};

/// The step of the gate's clock, by which a release can seem early.
const CLOCK_STEP: Duration = Duration::from_millis(1);

fn quiet_gate() -> RateGate {
    RateGate::new()
        .wake_jitter(Duration::ZERO)
        .pacing(Duration::ZERO, Duration::ZERO)
}

#[tokio::test]
async fn pauses_every_request_after_a_429() {
    let server = MockServer::start(|hit, _| match hit {
        1 => Reply::status(429).header("Retry-After", "1"),
        _ => Reply::status(200).body("ok"),
    })
    .await;
    let gate = quiet_gate();
    let client = Client::builder()
        .middleware(gate.clone())
        .retry(RetryPolicy::none())
        .build()
        .unwrap();

    let start = Instant::now();
    let refused = client.get(server.url()).send().await.unwrap();
    assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(client.get(server.url()).text().await.unwrap(), "ok");
    assert!(
        start.elapsed() + CLOCK_STEP >= Duration::from_secs(1),
        "the tripped gate holds the next request until the window opens"
    );
    assert_eq!(server.hits(), 2);

    assert!(
        tokio::time::timeout(Duration::ZERO, gate.pass())
            .await
            .is_ok(),
        "an open gate costs nothing"
    );
}

#[tokio::test]
async fn paces_after_a_trip() {
    let gate = RateGate::new()
        .wake_jitter(Duration::ZERO)
        .pacing(Duration::from_millis(200), Duration::from_millis(800))
        .calm_after(Duration::from_secs(30));

    assert_eq!(
        gate.spacing(),
        Duration::ZERO,
        "an untripped gate never paces"
    );

    gate.trip(Duration::ZERO);
    assert_eq!(
        gate.spacing(),
        Duration::from_millis(200),
        "first trip opens a gap"
    );
    gate.trip(Duration::ZERO);
    assert_eq!(
        gate.spacing(),
        Duration::from_millis(400),
        "repeat trips widen it"
    );
    gate.trip(Duration::ZERO);
    gate.trip(Duration::ZERO);
    assert_eq!(
        gate.spacing(),
        Duration::from_millis(800),
        "widening stops at the cap"
    );

    let start = Instant::now();
    gate.pass().await;
    gate.pass().await;
    gate.pass().await;
    assert!(
        start.elapsed() >= Duration::from_millis(1500),
        "callers are spaced by the gap instead of released together, got {:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn holds_every_concurrent_waiter_until_the_window_opens() {
    let gate = quiet_gate();
    let start = Instant::now();
    gate.trip(Duration::from_millis(600));

    let waiters: Vec<_> = (0..8)
        .map(|_| {
            let gate = gate.clone();
            tokio::spawn(async move {
                gate.pass().await;
                start.elapsed()
            })
        })
        .collect();

    for waiter in waiters {
        let waited = waiter.await.unwrap();
        assert!(
            waited + CLOCK_STEP >= Duration::from_millis(600),
            "every concurrent caller serves the whole window, got {waited:?}"
        );
    }
}

#[tokio::test]
async fn waiters_honor_a_deadline_that_moves_while_they_sleep() {
    let gate = quiet_gate();
    gate.trip(Duration::from_secs(1));

    let start = Instant::now();
    let waiters: Vec<_> = (0..4)
        .map(|_| {
            let gate = gate.clone();
            tokio::spawn(async move {
                gate.pass().await;
                start.elapsed()
            })
        })
        .collect();

    tokio::time::sleep(Duration::from_millis(150)).await;
    gate.trip(Duration::from_millis(1100));

    for waiter in waiters {
        let waited = waiter.await.unwrap();
        assert!(
            waited >= Duration::from_millis(1200),
            "a sleeping waiter re-reads the extended deadline, got {waited:?}"
        );
    }
}

#[tokio::test]
async fn replays_after_a_closure_leave_one_gap_apart() {
    let gate = RateGate::new()
        .wake_jitter(Duration::ZERO)
        .pacing(Duration::from_millis(100), Duration::from_millis(100));
    let start = Instant::now();
    gate.trip(Duration::from_millis(200));

    let waiters: Vec<_> = (0..4)
        .map(|_| {
            let gate = gate.clone();
            tokio::spawn(async move {
                gate.pass().await;
                start.elapsed()
            })
        })
        .collect();

    let mut releases = Vec::new();
    for waiter in waiters {
        releases.push(waiter.await.unwrap());
    }
    releases.sort();

    for (release, turn) in releases.iter().zip([200, 300, 400, 500]) {
        assert!(
            *release + CLOCK_STEP >= Duration::from_millis(turn),
            "no replay leaves before its turn: {releases:?}"
        );
    }
}

#[tokio::test]
async fn relaxes_after_a_calm_spell() {
    let gate = RateGate::new()
        .wake_jitter(Duration::ZERO)
        .pacing(Duration::from_millis(50), Duration::from_millis(50));
    let calming = gate.clone().calm_after(Duration::from_millis(200));

    gate.trip(Duration::ZERO);
    assert_eq!(gate.spacing(), Duration::from_millis(50));

    tokio::time::sleep(Duration::from_millis(260)).await;
    for _ in 0..2 {
        assert!(
            tokio::time::timeout(Duration::ZERO, calming.pass())
                .await
                .is_ok(),
            "and stops costing anything"
        );
    }
    assert_eq!(
        calming.spacing(),
        Duration::ZERO,
        "quiet source returns to full speed"
    );
}

#[tokio::test]
async fn a_trip_after_a_calm_spell_starts_at_the_first_gap() {
    let gate = RateGate::new().pacing(Duration::from_millis(50), Duration::from_millis(800));
    let calming = gate.clone().calm_after(Duration::from_millis(100));

    calming.trip(Duration::ZERO);
    tokio::time::sleep(Duration::from_millis(150)).await;
    calming.trip(Duration::ZERO);

    assert_eq!(gate.spacing(), Duration::from_millis(50));
}

#[tokio::test]
async fn an_unlimited_trip_keeps_the_gate_closed() {
    let gate = RateGate::new().wake_jitter(Duration::ZERO);
    gate.pass().await;
    tokio::time::sleep(Duration::from_millis(5)).await;

    gate.trip(Duration::MAX);

    let passed = tokio::time::timeout(Duration::from_millis(50), gate.pass()).await;
    assert!(passed.is_err(), "nobody passes a gate closed without end");
}

#[tokio::test]
async fn fixed_gap_spaces_requests() {
    let server = MockServer::start(|_, _| Reply::status(200).body("ok")).await;
    let client = Client::builder()
        .middleware(quiet_gate().gap(Duration::from_millis(120)))
        .build()
        .unwrap();

    let start = Instant::now();
    client.get(server.url()).text().await.unwrap();
    client.get(server.url()).text().await.unwrap();
    assert!(
        start.elapsed() >= Duration::from_millis(100),
        "the second request waits out the gap, got {:?}",
        start.elapsed()
    );
}
