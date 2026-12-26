use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use usbguard_tui_rs::backend::DbusBackend;
use usbguard_tui_rs::domain::backend::{
    BackendEvent, DeviceQuery, RawDevice, RawRule, UsbGuardBackend,
};
use usbguard_tui_rs::domain::error::BackendError;
use usbguard_tui_rs::domain::identity::ConnectionGeneration;
use usbguard_tui_rs::domain::reject::{RejectAnalysis, RejectImpact, analyze_reject_impact};
use usbguard_tui_rs::domain::rule::RuleRecord;
use usbguard_tui_rs::ui::text::sanitize;

const TICK: Duration = Duration::from_secs(1);
const RECONCILE: Duration = Duration::from_secs(30);

pub enum WorkerCommand {
    Refresh,
    Shutdown,
}

pub enum WorkerEvent {
    Connecting,
    Connected(ConnectionGeneration),
    Disconnected(String),
    Devices(Vec<RawDevice>),
    Rules(Vec<RawRule>),
    ImplicitPolicyTarget(String),
    Backend(BackendEvent),
    RejectAnalysis(RejectAnalysis),
    DeviceReadError(String),
    RuleReadError(String),
    ParameterReadError(String),
}

pub struct WorkerHandle {
    pub events: Receiver<WorkerEvent>,
    pub commands: UnboundedSender<WorkerCommand>,
}

pub fn spawn_system_worker() -> WorkerHandle {
    let (event_tx, event_rx) = mpsc::channel();
    let (command_tx, command_rx) = unbounded_channel();
    let error_tx = event_tx.clone();
    let spawn = thread::Builder::new()
        .name("usbguard-dbus-worker".to_owned())
        .spawn(move || {
            if let Err(error) = worker_main(command_rx, event_tx.clone()) {
                let _ = event_tx.send(WorkerEvent::Disconnected(error));
            }
        });
    if let Err(error) = spawn {
        let _ = error_tx.send(WorkerEvent::Disconnected(format!(
            "could not start backend worker: {error}"
        )));
    }
    WorkerHandle {
        events: event_rx,
        commands: command_tx,
    }
}

fn worker_main(
    commands: UnboundedReceiver<WorkerCommand>,
    events: Sender<WorkerEvent>,
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start Tokio runtime: {error}"))?;
    runtime.block_on(worker_loop(commands, events));
    Ok(())
}

async fn worker_loop(mut commands: UnboundedReceiver<WorkerCommand>, events: Sender<WorkerEvent>) {
    let mut generation = 0_u64;
    let mut backoff = Duration::from_secs(1);
    loop {
        let _ = events.send(WorkerEvent::Connecting);
        match DbusBackend::connect_system().await {
            Ok(backend) => {
                backoff = Duration::from_secs(1);
                generation += 1;
                let _ = events.send(WorkerEvent::Connected(ConnectionGeneration::new(
                    generation,
                )));
                let exit = run_connected(backend, &mut commands, &events).await;
                let _ = events.send(WorkerEvent::Disconnected(exit.reason));
                if exit.shutdown {
                    return;
                }
            }
            Err(error) => {
                let _ = events.send(WorkerEvent::Disconnected(error.to_string()));
            }
        }

        let sleep = tokio::time::sleep(backoff);
        tokio::pin!(sleep);
        tokio::select! {
            _ = &mut sleep => {}
            command = commands.recv() => match command {
                Some(WorkerCommand::Shutdown) | None => return,
                Some(WorkerCommand::Refresh) => {
                    backoff = Duration::from_secs(1);
                }
            }
        }
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

struct SessionExit {
    reason: String,
    shutdown: bool,
}

async fn run_connected(
    backend: DbusBackend,
    commands: &mut UnboundedReceiver<WorkerCommand>,
    events: &Sender<WorkerEvent>,
) -> SessionExit {
    let mut stream = match backend.subscribe_events() {
        Ok(stream) => stream,
        Err(error) => return SessionExit::reconnect(error.to_string()),
    };
    if let Some(reason) = refresh_once(&backend, events).await {
        return SessionExit::reconnect(reason);
    }
    let mut dirty = false;
    let mut last_refresh = Instant::now();
    let mut tick = tokio::time::interval(TICK);
    tick.tick().await;

    loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(WorkerCommand::Shutdown) | None => return SessionExit::shutdown(),
                Some(WorkerCommand::Refresh) => {
                    if let Some(reason) = refresh_once(&backend, events).await {
                        return SessionExit::reconnect(reason);
                    }
                    dirty = false;
                    last_refresh = Instant::now();
                }
            },
            event = stream.next() => match event {
                Some(event) => {
                    let lost = matches!(event, BackendEvent::SubscriptionLost { .. });
                    if events.send(WorkerEvent::Backend(event)).is_err() {
                        return SessionExit::shutdown();
                    }
                    if lost {
                        return SessionExit::reconnect(
                            "D-Bus signal subscription was lost",
                        );
                    }
                    dirty = true;
                }
                None => return SessionExit::reconnect("D-Bus event stream ended"),
            },
            _ = tick.tick() => {
                if dirty || last_refresh.elapsed() >= RECONCILE {
                    if let Some(reason) = refresh_once(&backend, events).await {
                        return SessionExit::reconnect(reason);
                    }
                    dirty = false;
                    last_refresh = Instant::now();
                }
            }
        }
    }
}

impl SessionExit {
    fn reconnect(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            shutdown: false,
        }
    }

    fn shutdown() -> Self {
        Self {
            reason: "shutdown".to_owned(),
            shutdown: true,
        }
    }
}

/// Performs one complete read-only refresh. Returns a reason to reconnect only
/// when the transport appears to be down.
async fn refresh_once(backend: &DbusBackend, events: &Sender<WorkerEvent>) -> Option<String> {
    let devices = backend.list_devices(&DeviceQuery::All).await;
    let rules = backend.list_rules("").await;
    let parameter = backend.get_parameter("ImplicitPolicyTarget").await;

    let mut fatal = None;
    if let Err(error) = &devices {
        let _ = events.send(WorkerEvent::DeviceReadError(error.to_string()));
        fatal = fatal.or_else(|| connection_failure(error));
    }
    if let Err(error) = &rules {
        let _ = events.send(WorkerEvent::RuleReadError(error.to_string()));
        fatal = fatal.or_else(|| connection_failure(error));
    }
    if let Err(error) = &parameter {
        let _ = events.send(WorkerEvent::ParameterReadError(error.to_string()));
    }

    let devices = match devices {
        Ok(devices) => {
            let _ = events.send(WorkerEvent::Devices(devices.clone()));
            Some(devices)
        }
        Err(_) => None,
    };
    let rules = match rules {
        Ok(rules) => {
            let _ = events.send(WorkerEvent::Rules(rules.clone()));
            Some(rules)
        }
        Err(_) => None,
    };
    if let Ok(parameter) = parameter {
        let _ = events.send(WorkerEvent::ImplicitPolicyTarget(parameter));
    }

    if fatal.is_some() {
        return fatal;
    }
    if let (Some(devices), Some(rules)) = (devices, rules) {
        let rule_records: Vec<RuleRecord> = rules
            .iter()
            .map(|rule| RuleRecord::parse(rule.id, &rule.text))
            .collect();
        let device_ids: Vec<_> = devices.iter().map(|device| device.id).collect();
        let analysis = analyze_reject_impact(backend, &rule_records, &device_ids).await;
        let _ = events.send(WorkerEvent::RejectAnalysis(analysis));
    }
    None
}

fn connection_failure(error: &BackendError) -> Option<String> {
    match error {
        BackendError::Unavailable(detail)
        | BackendError::Timeout(detail)
        | BackendError::Subscription(detail) => Some(detail.clone()),
        _ => None,
    }
}

pub fn probe_blocking() -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start Tokio runtime: {error}"))?;
    runtime.block_on(probe())
}

async fn probe() -> Result<(), String> {
    let backend = DbusBackend::connect_system()
        .await
        .map_err(|error| error.to_string())?;
    let devices = backend
        .list_devices(&DeviceQuery::All)
        .await
        .map_err(|error| error.to_string())?;
    let rules = backend
        .list_rules("")
        .await
        .map_err(|error| error.to_string())?;
    let parameter = backend
        .get_parameter("ImplicitPolicyTarget")
        .await
        .map_err(|error| error.to_string())?;
    let rule_records: Vec<RuleRecord> = rules
        .iter()
        .map(|rule| RuleRecord::parse(rule.id, &rule.text))
        .collect();
    let device_ids: Vec<_> = devices.iter().map(|device| device.id).collect();
    let analysis = analyze_reject_impact(&backend, &rule_records, &device_ids).await;

    println!("backend=dbus service=org.usbguard1 status=connected");
    println!(
        "devices={} rules={} implicit_policy_target={}",
        devices.len(),
        rules.len(),
        sanitize(&parameter, 80)
    );
    println!(
        "reject_candidates={} reject_probe_failed={} unparseable_rules={}",
        analysis.candidates.len(),
        analysis.failed_rule_ids.len(),
        analysis.unparseable_rule_ids.len()
    );
    for raw in &devices {
        let record = usbguard_tui_rs::domain::device::DeviceRecord::parse(raw.id, &raw.rule);
        let reject = match analysis.impact_for(raw.id) {
            Some(RejectImpact::Clear { .. }) => "clear",
            Some(RejectImpact::Candidate { .. }) => "candidate",
            Some(RejectImpact::Unknown { .. }) => "unknown",
            None => "unchecked",
        };
        println!(
            "device id={} target={} vid_pid={} name={} parse={} reject={}",
            record.id,
            record
                .target
                .map(|target| target.as_str())
                .unwrap_or("unknown"),
            sanitize(record.fingerprint.vid_pid.as_deref().unwrap_or("?"), 24),
            sanitize(&record.display_label(), 80),
            if record.is_complete() { "ok" } else { "error" },
            reject
        );
    }
    Ok(())
}
