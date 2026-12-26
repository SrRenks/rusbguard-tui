use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::message::{Flags, Header};
use zbus::object_server::SignalEmitter;

pub(super) struct TestBus {
    child: Option<Child>,
    directory: PathBuf,
    pub(super) address: String,
    _stdout: BufReader<ChildStdout>,
}

impl TestBus {
    pub(super) fn start() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "rusbguard-tui-mutation-{}-{unique}",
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
            .expect("dbus-daemon is required for mutation contract tests");
        let stdout = child.stdout.take().expect("dbus-daemon stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let address = line.trim().to_owned();
        assert!(!address.is_empty(), "dbus-daemon printed no address");
        Self {
            child: Some(child),
            directory,
            address,
            _stdout: reader,
        }
    }

    pub(super) fn stop_daemon(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for TestBus {
    fn drop(&mut self) {
        self.stop_daemon();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ObservedFlags {
    pub(super) no_auto_start: bool,
    pub(super) allow_interactive_auth: bool,
}

impl ObservedFlags {
    fn from_header(header: &Header<'_>) -> Self {
        let flags = header.primary().flags();
        Self {
            no_auto_start: flags.contains(Flags::NO_AUTO_START),
            allow_interactive_auth: flags.contains(Flags::ALLOW_INTERACTIVE_AUTH),
        }
    }

    pub(super) const fn none() -> Self {
        Self {
            no_auto_start: false,
            allow_interactive_auth: false,
        }
    }

    pub(super) const fn mutation() -> Self {
        Self {
            no_auto_start: true,
            allow_interactive_auth: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DeviceCall {
    pub(super) id: u32,
    pub(super) target: u32,
    pub(super) permanent: bool,
    pub(super) flags: ObservedFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RuleCall {
    pub(super) id: u32,
    pub(super) flags: ObservedFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Ok,
    AccessDenied,
    Failed,
    Delayed(Duration),
}

#[derive(Default)]
pub(super) struct FakeState {
    pub(super) device_calls: Mutex<Vec<DeviceCall>>,
    pub(super) rule_calls: Mutex<Vec<RuleCall>>,
    pub(super) read_flags: Mutex<Vec<ObservedFlags>>,
    pub(super) device_mode: Mutex<Mode>,
    pub(super) rule_mode: Mutex<Mode>,
    pub(super) devices: Mutex<Vec<(u32, String)>>,
    pub(super) rules: Mutex<Vec<(u32, String)>>,
    pub(super) parameter: Mutex<String>,
}

impl FakeState {
    pub(super) fn set_device_mode(&self, mode: Mode) {
        *self.device_mode.lock().unwrap() = mode;
    }

    pub(super) fn set_rule_mode(&self, mode: Mode) {
        *self.rule_mode.lock().unwrap() = mode;
    }

    pub(super) fn device_call_count(&self) -> usize {
        self.device_calls.lock().unwrap().len()
    }

    pub(super) fn rule_call_count(&self) -> usize {
        self.rule_calls.lock().unwrap().len()
    }
}

struct RootFake {
    state: Arc<FakeState>,
}

#[zbus::interface(name = "org.usbguard1")]
impl RootFake {
    #[zbus(name = "getParameter")]
    fn get_parameter(
        &self,
        #[zbus(header)] header: Header<'_>,
        name: &str,
    ) -> zbus::fdo::Result<String> {
        self.state
            .read_flags
            .lock()
            .unwrap()
            .push(ObservedFlags::from_header(&header));
        let _ = name;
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
    fn list_rules(
        &self,
        #[zbus(header)] header: Header<'_>,
        label: &str,
    ) -> zbus::fdo::Result<Vec<(u32, String)>> {
        self.state
            .read_flags
            .lock()
            .unwrap()
            .push(ObservedFlags::from_header(&header));
        let _ = label;
        Ok(self.state.rules.lock().unwrap().clone())
    }

    #[zbus(name = "removeRule")]
    async fn remove_rule(
        &self,
        #[zbus(header)] header: Header<'_>,
        id: u32,
    ) -> zbus::fdo::Result<()> {
        self.state.rule_calls.lock().unwrap().push(RuleCall {
            id,
            flags: ObservedFlags::from_header(&header),
        });
        let mode = *self.state.rule_mode.lock().unwrap();
        match mode {
            Mode::Ok => Ok(()),
            Mode::AccessDenied => Err(zbus::fdo::Error::AccessDenied("Not authorized.".to_owned())),
            Mode::Failed => Err(zbus::fdo::Error::Failed(
                "daemon rejected rule removal".to_owned(),
            )),
            Mode::Delayed(delay) => {
                tokio::time::sleep(delay).await;
                Ok(())
            }
        }
    }
}

struct DevicesFake {
    state: Arc<FakeState>,
}

#[zbus::interface(name = "org.usbguard.Devices1")]
impl DevicesFake {
    #[zbus(name = "listDevices")]
    fn list_devices(
        &self,
        #[zbus(header)] header: Header<'_>,
        query: &str,
    ) -> zbus::fdo::Result<Vec<(u32, String)>> {
        self.state
            .read_flags
            .lock()
            .unwrap()
            .push(ObservedFlags::from_header(&header));
        let _ = query;
        Ok(self.state.devices.lock().unwrap().clone())
    }

    #[zbus(name = "applyDevicePolicy")]
    async fn apply_device_policy(
        &self,
        #[zbus(header)] header: Header<'_>,
        id: u32,
        target: u32,
        permanent: bool,
    ) -> zbus::fdo::Result<u32> {
        self.state.device_calls.lock().unwrap().push(DeviceCall {
            id,
            target,
            permanent,
            flags: ObservedFlags::from_header(&header),
        });
        let mode = *self.state.device_mode.lock().unwrap();
        match mode {
            Mode::Ok => Ok(42),
            Mode::AccessDenied => Err(zbus::fdo::Error::AccessDenied("Not authorized.".to_owned())),
            Mode::Failed => Err(zbus::fdo::Error::Failed(
                "daemon rejected device policy".to_owned(),
            )),
            Mode::Delayed(delay) => {
                tokio::time::sleep(delay).await;
                Ok(42)
            }
        }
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

pub(super) async fn start_fake(address: &str, state: Arc<FakeState>) -> zbus::Connection {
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
