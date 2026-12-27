use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::stream;
use tokio::sync::{Mutex as AsyncMutex, mpsc, oneshot};
use tokio::task::JoinHandle;
use zbus::Connection;
use zbus::proxy;

use crate::backend::sysfs::SysfsMetadataReader;
use crate::domain::backend::{
    BackendEvent, BackendEventStream, DeviceQuery, RawDevice, RawRule, UsbGuardBackend,
};
use crate::domain::error::BackendError;
use crate::domain::identity::{DeviceId, RuleId};

mod mutation;
#[cfg(test)]
mod mutation_fixture;
#[cfg(test)]
mod mutation_tests;
#[cfg(test)]
mod owner_tests;
mod signals;

pub const SERVICE_NAME: &str = "org.usbguard1";
pub const SERVICE_PATH: &str = "/org/usbguard1";
pub const POLICY_PATH: &str = "/org/usbguard1/Policy";
pub const DEVICES_PATH: &str = "/org/usbguard1/Devices";
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
pub const MUTATION_TIMEOUT: Duration = Duration::from_secs(120);
const SIGNAL_CHANNEL_CAPACITY: usize = 128;

#[proxy(
    default_service = "org.usbguard1",
    default_path = "/org/usbguard1",
    interface = "org.usbguard1"
)]
trait UsbGuardRoot {
    #[zbus(name = "getParameter")]
    fn get_parameter(&self, name: &str) -> zbus::Result<String>;

    #[zbus(signal)]
    fn exception_message(
        &self,
        context: String,
        object: String,
        reason: String,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    fn property_parameter_changed(
        &self,
        name: String,
        value_old: String,
        value_new: String,
    ) -> zbus::Result<()>;
}

#[proxy(
    default_service = "org.usbguard1",
    default_path = "/org/usbguard1/Policy",
    interface = "org.usbguard.Policy1"
)]
trait UsbGuardPolicy {
    #[zbus(name = "listRules")]
    fn list_rules(&self, label: &str) -> zbus::Result<Vec<(u32, String)>>;

    #[zbus(name = "removeRule", no_autostart, allow_interactive_auth)]
    fn remove_rule(&self, id: u32) -> zbus::Result<()>;
}

#[proxy(
    default_service = "org.usbguard1",
    default_path = "/org/usbguard1/Devices",
    interface = "org.usbguard.Devices1"
)]
trait UsbGuardDevices {
    #[zbus(name = "listDevices")]
    fn list_devices(&self, query: &str) -> zbus::Result<Vec<(u32, String)>>;

    #[zbus(name = "applyDevicePolicy", no_autostart, allow_interactive_auth)]
    fn apply_device_policy(&self, id: u32, target: u32, permanent: bool) -> zbus::Result<u32>;

    #[zbus(signal)]
    fn device_presence_changed(
        &self,
        id: u32,
        event: u32,
        target: u32,
        device_rule: String,
        attributes: HashMap<String, String>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    fn device_policy_changed(
        &self,
        id: u32,
        target_old: u32,
        target_new: u32,
        device_rule: String,
        rule_id: u32,
        attributes: HashMap<String, String>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    fn device_policy_applied(
        &self,
        id: u32,
        target_new: u32,
        device_rule: String,
        rule_id: u32,
        attributes: HashMap<String, String>,
    ) -> zbus::Result<()>;
}

pub struct DbusBackend {
    connection: Connection,
    events: Mutex<Option<mpsc::Receiver<BackendEvent>>>,
    signal_tasks: Vec<JoinHandle<()>>,
    mutation_timeout: Duration,
    mutation_slot: AsyncMutex<()>,
    dropped_signals: Arc<AtomicU64>,
    sysfs_metadata: Option<SysfsMetadataReader>,
}

impl DbusBackend {
    pub async fn connect_system() -> Result<Self, BackendError> {
        let connection = Connection::system().await.map_err(map_zbus_error)?;
        Self::from_connection_with_mutation_timeout(
            connection,
            MUTATION_TIMEOUT,
            Some(SysfsMetadataReader::system()),
        )
        .await
    }

    pub async fn connect_address(address: &str) -> Result<Self, BackendError> {
        let connection = zbus::connection::Builder::address(address)
            .build()
            .await
            .map_err(map_zbus_error)?;
        Self::from_connection_with_mutation_timeout(connection, MUTATION_TIMEOUT, None).await
    }

    #[cfg(test)]
    async fn connect_address_with_mutation_timeout(
        address: &str,
        mutation_timeout: Duration,
    ) -> Result<Self, BackendError> {
        let connection = zbus::connection::Builder::address(address)
            .build()
            .await
            .map_err(map_zbus_error)?;
        Self::from_connection_with_mutation_timeout(connection, mutation_timeout, None).await
    }

    async fn from_connection_with_mutation_timeout(
        connection: Connection,
        mutation_timeout: Duration,
        sysfs_metadata: Option<SysfsMetadataReader>,
    ) -> Result<Self, BackendError> {
        let (sender, receiver) = mpsc::channel(SIGNAL_CHANNEL_CAPACITY);
        let dropped_signals = Arc::new(AtomicU64::new(0));
        let event_sender = signals::EventSender::new(sender, Arc::clone(&dropped_signals));
        let mut handles = Vec::new();
        let mut ready_receivers = Vec::new();
        let (ready_tx, ready_rx) = oneshot::channel();
        handles.push(tokio::spawn(signals::run_device_presence_signals(
            connection.clone(),
            event_sender.clone(),
            ready_tx,
        )));
        ready_receivers.push(("DevicePresenceChanged", ready_rx));
        let (ready_tx, ready_rx) = oneshot::channel();
        handles.push(tokio::spawn(signals::run_device_policy_changed_signals(
            connection.clone(),
            event_sender.clone(),
            ready_tx,
        )));
        ready_receivers.push(("DevicePolicyChanged", ready_rx));
        let (ready_tx, ready_rx) = oneshot::channel();
        handles.push(tokio::spawn(signals::run_device_policy_applied_signals(
            connection.clone(),
            event_sender.clone(),
            ready_tx,
        )));
        ready_receivers.push(("DevicePolicyApplied", ready_rx));
        let (ready_tx, ready_rx) = oneshot::channel();
        handles.push(tokio::spawn(signals::run_exception_signals(
            connection.clone(),
            event_sender.clone(),
            ready_tx,
        )));
        ready_receivers.push(("ExceptionMessage", ready_rx));
        let (ready_tx, ready_rx) = oneshot::channel();
        handles.push(tokio::spawn(signals::run_parameter_signals(
            connection.clone(),
            event_sender.clone(),
            ready_tx,
        )));
        ready_receivers.push(("PropertyParameterChanged", ready_rx));
        let (ready_tx, ready_rx) = oneshot::channel();
        handles.push(tokio::spawn(signals::run_service_owner_signals(
            connection.clone(),
            event_sender.clone(),
            ready_tx,
        )));
        ready_receivers.push(("NameOwnerChanged", ready_rx));

        match wait_for_subscriptions(ready_receivers).await {
            Ok(()) => Ok(Self {
                connection,
                events: Mutex::new(Some(receiver)),
                signal_tasks: handles,
                mutation_timeout: mutation_timeout.min(MUTATION_TIMEOUT),
                mutation_slot: AsyncMutex::new(()),
                dropped_signals,
                sysfs_metadata,
            }),
            Err(error) => {
                for handle in handles {
                    handle.abort();
                }
                Err(error)
            }
        }
    }
}

impl Drop for DbusBackend {
    fn drop(&mut self) {
        // Signal tasks hold cloned connections. Abort them so reconnecting
        // does not leave old subscriptions and connections alive.
        for handle in &self.signal_tasks {
            handle.abort();
        }
    }
}

type ReadySender = oneshot::Sender<Result<(), BackendError>>;

async fn wait_for_subscriptions(
    receivers: Vec<(&'static str, oneshot::Receiver<Result<(), BackendError>>)>,
) -> Result<(), BackendError> {
    let wait = async {
        for (name, receiver) in receivers {
            match receiver.await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => return Err(error),
                Err(_) => {
                    return Err(BackendError::Subscription(format!(
                        "{name} subscription task stopped before setup"
                    )));
                }
            }
        }
        Ok(())
    };
    tokio::time::timeout(CALL_TIMEOUT, wait)
        .await
        .map_err(|_| BackendError::Timeout("waiting for D-Bus signal subscriptions".to_owned()))?
}

impl UsbGuardBackend for DbusBackend {
    async fn list_devices(&self, query: &DeviceQuery) -> Result<Vec<RawDevice>, BackendError> {
        let proxy = zbus_timeout(UsbGuardDevicesProxy::new(&self.connection)).await?;
        let enrich = matches!(query, DeviceQuery::All);
        let query = match query {
            DeviceQuery::All => "match".to_owned(),
            DeviceQuery::MatchSelector(selector) => {
                if selector.is_empty() {
                    "match".to_owned()
                } else {
                    format!("match {selector}")
                }
            }
        };
        let devices = zbus_timeout(proxy.list_devices(&query)).await?;
        Ok(devices
            .into_iter()
            .map(|(id, rule)| {
                let mut device = RawDevice {
                    id: DeviceId::new(id),
                    rule,
                    metadata: None,
                };
                if enrich {
                    device.metadata = self
                        .sysfs_metadata
                        .as_ref()
                        .map(|reader| reader.read(&device));
                }
                device
            })
            .collect())
    }

    async fn list_rules(&self, label: &str) -> Result<Vec<RawRule>, BackendError> {
        let proxy = zbus_timeout(UsbGuardPolicyProxy::new(&self.connection)).await?;
        let rules = zbus_timeout(proxy.list_rules(label)).await?;
        Ok(rules
            .into_iter()
            .map(|(id, text)| RawRule {
                id: RuleId::new(id),
                text,
            })
            .collect())
    }

    async fn get_parameter(&self, name: &str) -> Result<String, BackendError> {
        let proxy = zbus_timeout(UsbGuardRootProxy::new(&self.connection)).await?;
        zbus_timeout(proxy.get_parameter(name)).await
    }

    fn subscribe_events(&self) -> Result<BackendEventStream, BackendError> {
        let receiver = self
            .events
            .lock()
            .map_err(|_| BackendError::Subscription("event channel lock poisoned".to_owned()))?
            .take()
            .ok_or_else(|| {
                BackendError::Subscription("event stream already subscribed".to_owned())
            })?;
        let stream = stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|event| (event, receiver))
        });
        Ok(Box::pin(stream))
    }

    fn take_dropped_signal_count(&self) -> u64 {
        self.dropped_signals.swap(0, Ordering::SeqCst)
    }
}

async fn zbus_timeout<T>(future: impl Future<Output = zbus::Result<T>>) -> Result<T, BackendError> {
    match tokio::time::timeout(CALL_TIMEOUT, future).await {
        Ok(result) => result.map_err(map_zbus_error),
        Err(_) => Err(BackendError::Timeout("D-Bus call timed out".to_owned())),
    }
}

fn map_zbus_error(error: zbus::Error) -> BackendError {
    match error {
        zbus::Error::FDO(error) => map_fdo_error(*error),
        zbus::Error::MethodError(name, detail, _) => {
            let name = name.to_string();
            let detail = detail.unwrap_or_default();
            if name.contains("AccessDenied") || name.contains("NotAuthorized") {
                BackendError::PermissionDenied(detail)
            } else if name.contains("ServiceUnknown")
                || name.contains("NameHasNoOwner")
                || name.contains("NoServer")
            {
                BackendError::Unavailable(format!("{name}: {detail}"))
            } else {
                BackendError::Protocol(format!("{name}: {detail}"))
            }
        }
        zbus::Error::InputOutput(error) => BackendError::Unavailable(error.to_string()),
        zbus::Error::Connection(error, _) => BackendError::Unavailable(error.to_string()),
        zbus::Error::InvalidReply => BackendError::Protocol("invalid D-Bus reply".to_owned()),
        zbus::Error::Failure(error) => BackendError::Protocol(error),
        zbus::Error::IncorrectType
        | zbus::Error::SignatureMismatch(_, _)
        | zbus::Error::SignatureParse(_)
        | zbus::Error::InvalidField
        | zbus::Error::MissingField
        | zbus::Error::MissingParameter(_) => {
            BackendError::Protocol("D-Bus type or signature error".to_owned())
        }
        other => BackendError::Internal(other.to_string()),
    }
}

fn map_fdo_error(error: zbus::fdo::Error) -> BackendError {
    use zbus::fdo::Error as Fdo;
    match error {
        Fdo::AccessDenied(detail) | Fdo::AuthFailed(detail) => {
            BackendError::PermissionDenied(detail)
        }
        Fdo::Failed(detail)
            if detail
                .to_ascii_lowercase()
                .contains("not connected to the daemon") =>
        {
            BackendError::Unavailable(detail)
        }
        Fdo::Failed(detail) if detail.to_ascii_lowercase().contains("not authorized") => {
            BackendError::PermissionDenied(detail)
        }
        Fdo::ServiceUnknown(detail)
        | Fdo::NameHasNoOwner(detail)
        | Fdo::NoServer(detail)
        | Fdo::Disconnected(detail)
        | Fdo::NoReply(detail)
        | Fdo::IOError(detail) => BackendError::Unavailable(detail),
        Fdo::Timeout(detail) | Fdo::TimedOut(detail) => BackendError::Timeout(detail),
        Fdo::UnknownMethod(detail)
        | Fdo::UnknownObject(detail)
        | Fdo::UnknownInterface(detail)
        | Fdo::InvalidArgs(detail)
        | Fdo::InvalidSignature(detail) => BackendError::Protocol(detail),
        other => BackendError::Protocol(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_absence_is_mapped_to_unavailable() {
        let error = zbus::fdo::Error::ServiceUnknown("not activatable".to_owned());
        assert!(matches!(map_fdo_error(error), BackendError::Unavailable(_)));
    }

    #[test]
    fn access_denial_is_mapped_to_permission_denied() {
        let error = zbus::fdo::Error::AccessDenied("Not authorized.".to_owned());
        assert!(matches!(
            map_fdo_error(error),
            BackendError::PermissionDenied(_)
        ));
    }

    #[test]
    fn daemon_disconnect_message_is_unavailable() {
        let error = zbus::fdo::Error::Failed(
            "USBGuard DBus service is not connected to the daemon.".to_owned(),
        );
        assert!(matches!(map_fdo_error(error), BackendError::Unavailable(_)));
    }
}
