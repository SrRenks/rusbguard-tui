use usbguard_tui_rs::backend::DbusBackend;
use usbguard_tui_rs::domain::backend::{DeviceQuery, UsbGuardBackend};
use usbguard_tui_rs::domain::reject::{RejectImpact, analyze_reject_impact};
use usbguard_tui_rs::domain::rule::RuleRecord;
use usbguard_tui_rs::ui::text::sanitize;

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
