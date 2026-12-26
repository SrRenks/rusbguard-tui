use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use rusbguard_tui::backend::DbusBackend;
use rusbguard_tui::domain::backend::{BackendEvent, DeviceEventKind, DeviceQuery, UsbGuardBackend};
use rusbguard_tui::domain::device::AuthorizationTarget;
use rusbguard_tui::domain::error::BackendError;
use rusbguard_tui::domain::identity::DeviceId;
use zbus::object_server::SignalEmitter;

struct TestBus {
    child: Child,
    directory: std::path::PathBuf,
    address: String,
    _stdout: BufReader<ChildStdout>,
}

impl TestBus {
    fn start() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "rusbguard-tui-test-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--print-address=1", "--nofork"])
            .env("XDG_RUNTIME_DIR", &directory)
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("dbus-daemon is required for integration tests");
        let stdout = child.stdout.take().expect("dbus-daemon stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let address = line.trim().to_owned();
        assert!(!address.is_empty(), "dbus-daemon printed no address");
        Self {
            child,
            directory,
            address,
            _stdout: reader,
        }
    }
}

impl Drop for TestBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[derive(Default)]
struct FakeState {
    devices: Mutex<Vec<(u32, String)>>,
    rules: Mutex<Vec<(u32, String)>>,
    parameter: Mutex<String>,
    queries: Mutex<Vec<String>>,
    rule_labels: Mutex<Vec<String>>,
    fail_reads: AtomicBool,
}

struct RootFake {
    state: Arc<FakeState>,
}

#[zbus::interface(name = "org.usbguard1")]
impl RootFake {
    #[zbus(name = "getParameter")]
    fn get_parameter(&self, name: &str) -> zbus::fdo::Result<String> {
        self.state.queries.lock().unwrap().push(name.to_owned());
        if self.state.fail_reads.load(Ordering::SeqCst) {
            return Err(zbus::fdo::Error::AccessDenied("Not authorized.".to_owned()));
        }
        Ok(self.state.parameter.lock().unwrap().clone())
    }

    #[zbus(signal)]
    async fn exception_message(
        emitter: &SignalEmitter<'_>,
        context: String,
        object: String,
        reason: String,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn property_parameter_changed(
        emitter: &SignalEmitter<'_>,
        name: String,
        value_old: String,
        value_new: String,
    ) -> zbus::Result<()>;
}

struct PolicyFake {
    state: Arc<FakeState>,
}

#[zbus::interface(name = "org.usbguard.Policy1")]
impl PolicyFake {
    #[zbus(name = "listRules")]
    fn list_rules(&self, label: &str) -> zbus::fdo::Result<Vec<(u32, String)>> {
        self.state
            .rule_labels
            .lock()
            .unwrap()
            .push(label.to_owned());
        if self.state.fail_reads.load(Ordering::SeqCst) {
            return Err(zbus::fdo::Error::AccessDenied("Not authorized.".to_owned()));
        }
        Ok(self.state.rules.lock().unwrap().clone())
    }
}

struct DevicesFake {
    state: Arc<FakeState>,
}

#[zbus::interface(name = "org.usbguard.Devices1")]
impl DevicesFake {
    #[zbus(name = "listDevices")]
    fn list_devices(&self, query: &str) -> zbus::fdo::Result<Vec<(u32, String)>> {
        self.state
            .queries
            .lock()
            .unwrap()
            .push(format!("devices:{query}"));
        if self.state.fail_reads.load(Ordering::SeqCst) {
            return Err(zbus::fdo::Error::AccessDenied("Not authorized.".to_owned()));
        }
        Ok(self.state.devices.lock().unwrap().clone())
    }

    #[zbus(signal)]
    async fn device_presence_changed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        event: u32,
        target: u32,
        device_rule: String,
        attributes: HashMap<String, String>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn device_policy_changed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        target_old: u32,
        target_new: u32,
        device_rule: String,
        rule_id: u32,
        attributes: HashMap<String, String>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn device_policy_applied(
        emitter: &SignalEmitter<'_>,
        id: u32,
        target_new: u32,
        device_rule: String,
        rule_id: u32,
        attributes: HashMap<String, String>,
    ) -> zbus::Result<()>;
}

async fn start_fake(address: &str, state: Arc<FakeState>) -> zbus::Connection {
    zbus::connection::Builder::address(address)
        .name("org.usbguard1")
        .serve_at(
            "/org/usbguard1",
            RootFake {
                state: Arc::clone(&state),
            },
        )
        .serve_at(
            "/org/usbguard1/Policy",
            PolicyFake {
                state: Arc::clone(&state),
            },
        )
        .serve_at(
            "/org/usbguard1/Devices",
            DevicesFake {
                state: Arc::clone(&state),
            },
        )
        .build()
        .await
        .unwrap()
}

fn sample_state() -> Arc<FakeState> {
    let state = Arc::new(FakeState::default());
    *state.devices.lock().unwrap() = vec![
        (
            1,
            "allow id 1d6b:0002 serial \"ROOT-SERIAL\" name \"Root Hub\" \
             hash \"0123456789abcdef0123456789abcdef\" via-port \"usb1\""
                .to_owned(),
        ),
        (2, "block id 7777:8888 name \"USB Drive\"".to_owned()),
    ];
    *state.rules.lock().unwrap() = vec![
        (1, "allow id 1d6b:0002 name \"Root Hub\"".to_owned()),
        (2, "reject id 7777:8888 name \"USB Drive\"".to_owned()),
    ];
    *state.parameter.lock().unwrap() = "block".to_owned();
    state
}

#[tokio::test]
async fn reads_devices_rules_and_parameter_over_private_bus() {
    let bus = TestBus::start();
    let state = sample_state();
    let _server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();

    let devices = backend.list_devices(&DeviceQuery::All).await.unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].id, DeviceId::new(1));
    assert!(devices[0].rule.contains("Root Hub"));

    let rules = backend.list_rules("").await.unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[1].text, "reject id 7777:8888 name \"USB Drive\"");

    let parameter = backend.get_parameter("ImplicitPolicyTarget").await.unwrap();
    assert_eq!(parameter, "block");

    {
        let queries = state.queries.lock().unwrap();
        assert!(queries.contains(&"devices:match".to_owned()));
        assert!(queries.contains(&"ImplicitPolicyTarget".to_owned()));
    }
    assert_eq!(state.rule_labels.lock().unwrap().as_slice(), &[""]);
}

#[tokio::test]
async fn match_selector_query_is_forwarded_target_rewritten() {
    let bus = TestBus::start();
    let state = sample_state();
    let _server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    backend
        .list_devices(&DeviceQuery::MatchSelector(
            "id 7777:8888 name \"USB Drive\"".to_owned(),
        ))
        .await
        .unwrap();
    assert!(
        state
            .queries
            .lock()
            .unwrap()
            .contains(&"devices:match id 7777:8888 name \"USB Drive\"".to_owned())
    );
}

#[tokio::test]
async fn signal_contract_delivers_device_policy_change() {
    let bus = TestBus::start();
    let state = sample_state();
    let server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    let mut events = backend.subscribe_events().unwrap();
    let interface = server
        .object_server()
        .interface::<_, DevicesFake>("/org/usbguard1/Devices")
        .await
        .unwrap();
    DevicesFake::device_policy_changed(
        interface.signal_emitter(),
        2,
        1,
        0,
        "allow id 7777:8888 name \"USB Drive\"".to_owned(),
        7,
        HashMap::from([("name".to_owned(), "USB Drive".to_owned())]),
    )
    .await
    .unwrap();

    let event = tokio::time::timeout(Duration::from_secs(5), events.next())
        .await
        .expect("signal wait timed out")
        .expect("event stream ended");
    match event {
        BackendEvent::DevicePolicyChanged {
            id,
            target_old,
            target_new,
            rule_id,
            ..
        } => {
            assert_eq!(id, DeviceId::new(2));
            assert_eq!(target_old, AuthorizationTarget::Block);
            assert_eq!(target_new, AuthorizationTarget::Allow);
            assert_eq!(rule_id.get(), 7);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn device_presence_signal_is_decoded() {
    let bus = TestBus::start();
    let state = sample_state();
    let server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    let mut events = backend.subscribe_events().unwrap();
    let interface = server
        .object_server()
        .interface::<_, DevicesFake>("/org/usbguard1/Devices")
        .await
        .unwrap();
    DevicesFake::device_presence_changed(
        interface.signal_emitter(),
        3,
        1,
        0,
        "allow id 1234:5678 name \"Inserted\"".to_owned(),
        HashMap::new(),
    )
    .await
    .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(5), events.next())
        .await
        .expect("signal wait timed out")
        .expect("event stream ended");
    match event {
        BackendEvent::DevicePresenceChanged { id, event, .. } => {
            assert_eq!(id, DeviceId::new(3));
            assert_eq!(event, DeviceEventKind::Insert);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn remaining_signal_contracts_decode() {
    let bus = TestBus::start();
    let state = sample_state();
    let server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    let mut events = backend.subscribe_events().unwrap();
    let devices = server
        .object_server()
        .interface::<_, DevicesFake>("/org/usbguard1/Devices")
        .await
        .unwrap();
    let root = server
        .object_server()
        .interface::<_, RootFake>("/org/usbguard1")
        .await
        .unwrap();
    DevicesFake::device_policy_applied(
        devices.signal_emitter(),
        4,
        0,
        "allow id 2222:3333".to_owned(),
        9,
        HashMap::new(),
    )
    .await
    .unwrap();
    RootFake::exception_message(
        root.signal_emitter(),
        "context".to_owned(),
        "object".to_owned(),
        "reason".to_owned(),
    )
    .await
    .unwrap();
    RootFake::property_parameter_changed(
        root.signal_emitter(),
        "ImplicitPolicyTarget".to_owned(),
        "block".to_owned(),
        "reject".to_owned(),
    )
    .await
    .unwrap();

    let mut applied = false;
    let mut exception = false;
    let mut parameter = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(applied && exception && parameter) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let event = tokio::time::timeout(remaining, events.next())
            .await
            .expect("signal wait timed out")
            .expect("event stream ended");
        match event {
            BackendEvent::DevicePolicyApplied {
                id,
                target_new,
                rule_id,
                ..
            } => {
                assert_eq!(id, DeviceId::new(4));
                assert_eq!(target_new, AuthorizationTarget::Allow);
                assert_eq!(rule_id.get(), 9);
                applied = true;
            }
            BackendEvent::ExceptionMessage {
                context,
                object,
                reason,
            } => {
                assert_eq!(context, "context");
                assert_eq!(object, "object");
                assert_eq!(reason, "reason");
                exception = true;
            }
            BackendEvent::PropertyParameterChanged {
                name,
                value_old,
                value_new,
            } => {
                assert_eq!(name, "ImplicitPolicyTarget");
                assert_eq!(value_old, "block");
                assert_eq!(value_new, "reject");
                parameter = true;
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}

#[tokio::test]
async fn access_denied_is_mapped_to_permission_denied() {
    let bus = TestBus::start();
    let state = sample_state();
    let _server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    state.fail_reads.store(true, Ordering::SeqCst);
    let error = backend
        .list_devices(&DeviceQuery::All)
        .await
        .expect_err("fake service must reject reads");
    assert!(matches!(error, BackendError::PermissionDenied(_)));
}

#[tokio::test]
async fn missing_service_is_reported_as_unavailable_or_connect_failure() {
    let bus = TestBus::start();
    match DbusBackend::connect_address(&bus.address).await {
        Ok(backend) => {
            let error = backend
                .list_devices(&DeviceQuery::All)
                .await
                .expect_err("no service owns org.usbguard1");
            assert!(matches!(
                error,
                BackendError::Unavailable(_) | BackendError::Protocol(_)
            ));
        }
        Err(error) => assert!(matches!(
            error,
            BackendError::Unavailable(_) | BackendError::Subscription(_)
        )),
    }
}

#[tokio::test]
async fn stress_signal_burst_keeps_backend_queue_bounded_and_reports_drops() {
    let bus = TestBus::start();
    let state = sample_state();
    let server = start_fake(&bus.address, Arc::clone(&state)).await;
    let backend = DbusBackend::connect_address(&bus.address).await.unwrap();
    let mut events = backend.subscribe_events().unwrap();
    let root = server
        .object_server()
        .interface::<_, RootFake>("/org/usbguard1")
        .await
        .unwrap();
    let total = 500_u64;
    for index in 0..total {
        RootFake::exception_message(
            root.signal_emitter(),
            "stress".to_owned(),
            format!("event-{index}"),
            "burst".to_owned(),
        )
        .await
        .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(250)).await;
    let mut received = 0_u64;
    let mut dropped = 0_u64;
    let deadline = Instant::now() + Duration::from_secs(10);
    while received + dropped < total {
        dropped += backend.take_dropped_signal_count();
        if let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(20), events.next()).await {
            received += 1;
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    dropped += backend.take_dropped_signal_count();
    assert_eq!(received + dropped, total);
    assert!(dropped > 0, "burst did not exceed bounded queue");
    assert!(
        received <= 128,
        "signal queue exceeded bounded capacity: {received}"
    );
}
