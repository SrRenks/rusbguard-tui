use tokio::time::{Instant, timeout_at};
use zbus::fdo::Error as Fdo;

use crate::domain::action_guard::{
    DeviceAction, Persistence, VerifiedDeviceTarget, VerifiedDeviceTargetParts, VerifiedRuleTarget,
    VerifiedRuleTargetParts,
};
use crate::domain::backend::{
    MutationCallResult, MutationFailure, MutationUncertainty, UsbGuardMutationBackend,
};

use super::{DbusBackend, UsbGuardDevicesProxy, UsbGuardPolicyProxy};

impl UsbGuardMutationBackend for DbusBackend {
    async fn apply_temporary_device_policy(
        &self,
        target: VerifiedDeviceTarget<'_>,
    ) -> MutationCallResult {
        self.execute_device_mutation(target.into_parts()).await
    }

    async fn remove_rule(&self, target: VerifiedRuleTarget<'_>) -> MutationCallResult {
        self.execute_rule_mutation(target.into_parts()).await
    }
}

impl DbusBackend {
    async fn execute_device_mutation(
        &self,
        parts: VerifiedDeviceTargetParts,
    ) -> MutationCallResult {
        if !matches!(parts.persistence, Persistence::Temporary) {
            return not_sent("permanent device actions are disabled");
        }
        let target_number = match parts.action {
            DeviceAction::Allow | DeviceAction::Block => {
                parts.action.authorization_target().as_number()
            }
            DeviceAction::Reject => return not_sent("device action is not permitted"),
        };
        let deadline = Instant::now() + self.mutation_timeout;
        let _slot = match timeout_at(deadline, self.mutation_slot.lock()).await {
            Ok(slot) => slot,
            Err(_) => return pre_dispatch_timeout("device policy mutation"),
        };
        let proxy = match timeout_at(deadline, UsbGuardDevicesProxy::new(&self.connection)).await {
            Ok(Ok(proxy)) => proxy,
            Ok(Err(error)) => return pre_dispatch_error(error),
            Err(_) => return pre_dispatch_timeout("device policy mutation preparation"),
        };
        match timeout_at(
            deadline,
            proxy.apply_device_policy(parts.device_id.get(), target_number, false),
        )
        .await
        {
            Ok(Ok(_rule_id)) => MutationCallResult::Accepted,
            Ok(Err(error)) => classify_after_dispatch(error),
            Err(_) => {
                MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(
                    "device policy mutation timed out after dispatch".to_owned(),
                ))
            }
        }
    }

    async fn execute_rule_mutation(&self, parts: VerifiedRuleTargetParts) -> MutationCallResult {
        if !parts.provenance.is_session_added() {
            return not_sent("rule removal requires trusted session provenance");
        }
        let deadline = Instant::now() + self.mutation_timeout;
        let _slot = match timeout_at(deadline, self.mutation_slot.lock()).await {
            Ok(slot) => slot,
            Err(_) => return pre_dispatch_timeout("rule removal mutation"),
        };
        let proxy = match timeout_at(deadline, UsbGuardPolicyProxy::new(&self.connection)).await {
            Ok(Ok(proxy)) => proxy,
            Ok(Err(error)) => return pre_dispatch_error(error),
            Err(_) => return pre_dispatch_timeout("rule removal preparation"),
        };
        match timeout_at(deadline, proxy.remove_rule(parts.rule_id.get())).await {
            Ok(Ok(())) => MutationCallResult::Accepted,
            Ok(Err(error)) => classify_after_dispatch(error),
            Err(_) => {
                MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(
                    "rule removal mutation timed out after dispatch".to_owned(),
                ))
            }
        }
    }
}

fn not_sent(detail: &str) -> MutationCallResult {
    MutationCallResult::ConfirmedFailure(MutationFailure::NotSent(detail.to_owned()))
}

fn pre_dispatch_timeout(operation: &str) -> MutationCallResult {
    not_sent(&format!("{operation} timed out before dispatch"))
}

fn pre_dispatch_error(error: zbus::Error) -> MutationCallResult {
    not_sent(&format!(
        "mutation preparation failed before dispatch: {error}"
    ))
}

fn classify_after_dispatch(error: zbus::Error) -> MutationCallResult {
    match error {
        zbus::Error::FDO(error) => classify_fdo_mutation(*error),
        zbus::Error::MethodError(name, detail, _) => {
            classify_method_error(name.as_str(), detail.unwrap_or_default())
        }
        zbus::Error::InputOutput(error) | zbus::Error::Connection(error, _) => {
            MutationCallResult::OutcomeUnknown(MutationUncertainty::ConnectionLostAfterDispatch(
                error.to_string(),
            ))
        }
        zbus::Error::Failure(error) => {
            MutationCallResult::OutcomeUnknown(MutationUncertainty::TransportAfterDispatch(error))
        }
        zbus::Error::InvalidReply => MutationCallResult::OutcomeUnknown(
            MutationUncertainty::AmbiguousReply("invalid D-Bus reply after dispatch".to_owned()),
        ),
        zbus::Error::IncorrectType
        | zbus::Error::SignatureMismatch(_, _)
        | zbus::Error::SignatureParse(_)
        | zbus::Error::InvalidField
        | zbus::Error::MissingField
        | zbus::Error::MissingParameter(_) => MutationCallResult::OutcomeUnknown(
            MutationUncertainty::AmbiguousReply("malformed D-Bus reply after dispatch".to_owned()),
        ),
        other => MutationCallResult::OutcomeUnknown(MutationUncertainty::TransportAfterDispatch(
            other.to_string(),
        )),
    }
}

fn classify_method_error(name: &str, detail: String) -> MutationCallResult {
    let lower_name = name.to_ascii_lowercase();
    let lower_detail = detail.to_ascii_lowercase();
    let detail_text = if detail.is_empty() {
        name.to_owned()
    } else {
        format!("{name}: {detail}")
    };
    if lower_name.contains("accessdenied")
        || lower_name.contains("notauthorized")
        || lower_name.contains("authfailed")
        || lower_detail.contains("not authorized")
    {
        return MutationCallResult::ConfirmedFailure(MutationFailure::PermissionDenied(
            detail_text,
        ));
    }
    if lower_name.contains("serviceunknown")
        || lower_name.contains("namehasnoowner")
        || lower_name.contains("noserver")
    {
        return MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(detail_text));
    }
    if lower_name.contains("noreply")
        || lower_name.contains("timeout")
        || lower_name.contains("timedout")
    {
        return MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(
            detail_text,
        ));
    }
    if lower_name.contains("disconnected") || lower_name.contains("ioerror") {
        return MutationCallResult::OutcomeUnknown(
            MutationUncertainty::ConnectionLostAfterDispatch(detail_text),
        );
    }
    MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(detail_text))
}

fn classify_fdo_mutation(error: Fdo) -> MutationCallResult {
    use zbus::fdo::Error as Fdo;
    match error {
        Fdo::AccessDenied(detail) | Fdo::AuthFailed(detail) => {
            MutationCallResult::ConfirmedFailure(MutationFailure::PermissionDenied(detail))
        }
        Fdo::Failed(detail) => {
            if detail.to_ascii_lowercase().contains("not authorized") {
                MutationCallResult::ConfirmedFailure(MutationFailure::PermissionDenied(detail))
            } else {
                MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(detail))
            }
        }
        Fdo::Timeout(detail) | Fdo::TimedOut(detail) => {
            MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(detail))
        }
        Fdo::NoReply(detail) => MutationCallResult::OutcomeUnknown(
            MutationUncertainty::TimeoutAfterDispatch(format!("no reply after dispatch: {detail}")),
        ),
        Fdo::Disconnected(detail) | Fdo::IOError(detail) => MutationCallResult::OutcomeUnknown(
            MutationUncertainty::ConnectionLostAfterDispatch(detail),
        ),
        Fdo::ServiceUnknown(detail) | Fdo::NameHasNoOwner(detail) | Fdo::NoServer(detail) => {
            MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(format!(
                "destination unavailable: {detail}"
            )))
        }
        Fdo::UnknownMethod(detail)
        | Fdo::UnknownObject(detail)
        | Fdo::UnknownInterface(detail)
        | Fdo::InvalidArgs(detail)
        | Fdo::InvalidSignature(detail) => {
            MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(detail))
        }
        other => MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(other.to_string())),
    }
}

#[cfg(test)]
mod classification_tests {
    use super::*;
    use crate::domain::action_guard::MutationOutcome;
    use zbus::fdo::Error as Fdo;

    #[test]
    fn explicit_access_denial_and_failure_are_confirmed_failures() {
        assert!(matches!(
            classify_fdo_mutation(Fdo::AccessDenied("Not authorized.".to_owned())),
            MutationCallResult::ConfirmedFailure(MutationFailure::PermissionDenied(_))
        ));
        assert!(matches!(
            classify_fdo_mutation(Fdo::Failed("daemon rejected request".to_owned())),
            MutationCallResult::ConfirmedFailure(MutationFailure::Rejected(_))
        ));
    }

    #[test]
    fn timeout_no_reply_and_connection_loss_are_ambiguous() {
        assert!(matches!(
            classify_fdo_mutation(Fdo::Timeout("timed out".to_owned())),
            MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(_))
        ));
        assert!(matches!(
            classify_fdo_mutation(Fdo::NoReply("no reply".to_owned())),
            MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(_))
        ));
        assert!(matches!(
            classify_fdo_mutation(Fdo::Disconnected("disconnected".to_owned())),
            MutationCallResult::OutcomeUnknown(MutationUncertainty::ConnectionLostAfterDispatch(_))
        ));
    }

    #[test]
    fn malformed_reply_is_ambiguous() {
        assert!(matches!(
            classify_after_dispatch(zbus::Error::InvalidReply),
            MutationCallResult::OutcomeUnknown(MutationUncertainty::AmbiguousReply(_))
        ));
    }

    #[test]
    fn result_maps_to_operation_outcome_without_claiming_observation() {
        assert_eq!(
            MutationCallResult::Accepted.operation_outcome(),
            MutationOutcome::Accepted
        );
        assert_eq!(
            MutationCallResult::ConfirmedFailure(MutationFailure::NotSent("not sent".to_owned()))
                .operation_outcome(),
            MutationOutcome::NotApplied
        );
        assert_eq!(
            MutationCallResult::OutcomeUnknown(MutationUncertainty::TimeoutAfterDispatch(
                "timed out".to_owned()
            ))
            .operation_outcome(),
            MutationOutcome::OutcomeUnknown
        );
    }
}
