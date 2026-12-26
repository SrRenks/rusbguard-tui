use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;

use crate::domain::backend::{BackendEvent, DeviceQuery, UsbGuardBackend};
use crate::domain::error::BackendError;

use super::DbusBackend;
use super::mutation_fixture::{FakeState, TestBus, start_fake};

#[tokio::test]
async fn service_owner_loss_is_delivered_and_reads_become_unavailable() {
    let bus = TestBus::start();
    let fake = Arc::new(FakeState::default());
    let server = start_fake(&bus.address, Arc::clone(&fake)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    let mut events = backend.subscribe_events().unwrap();
    drop(server);

    let owner_lost = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match events.next().await {
                Some(BackendEvent::ServiceOwnerChanged {
                    has_owner: false, ..
                }) => break,
                Some(_) => continue,
                None => panic!("event stream ended before owner-loss notification"),
            }
        }
    })
    .await;
    owner_lost.expect("NameOwnerChanged was not delivered");

    let error = backend
        .list_devices(&DeviceQuery::All)
        .await
        .expect_err("read must fail after the service owner disappears");
    assert!(
        matches!(error, BackendError::Unavailable(_)),
        "unexpected error: {error:?}"
    );
}
