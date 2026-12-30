//! Device filter, sorting and column visibility state.

use crate::domain::device::AuthorizationTarget;
use crate::domain::placement::PlacementExposure;

pub(crate) fn cycle_values<T: Copy + PartialEq>(values: &[T], current: T, delta: isize) -> T {
    let Some(position) = values.iter().position(|value| *value == current) else {
        return values[0];
    };
    let len = values.len() as isize;
    let next = (position as isize + delta).rem_euclid(len) as usize;
    values[next]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementFilter {
    #[default]
    Any,
    External,
    Internal,
    RootHub,
    Unknown,
}

impl PlacementFilter {
    const ALL: [Self; 5] = [
        Self::Any,
        Self::External,
        Self::Internal,
        Self::RootHub,
        Self::Unknown,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::External => "E External",
            Self::Internal => "I Internal",
            Self::RootHub => "R Root hub",
            Self::Unknown => "? Unknown",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::External => "E",
            Self::Internal => "I",
            Self::RootHub => "R",
            Self::Unknown => "?",
        }
    }

    pub(crate) const fn matches(self, exposure: PlacementExposure) -> bool {
        match self {
            Self::Any => true,
            Self::External => matches!(exposure, PlacementExposure::External),
            Self::Internal => matches!(exposure, PlacementExposure::Internal),
            Self::RootHub => matches!(exposure, PlacementExposure::RootHub),
            Self::Unknown => matches!(exposure, PlacementExposure::Unknown),
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttachmentFilter {
    #[default]
    Any,
    Direct,
    HubOrDock,
}

impl AttachmentFilter {
    const ALL: [Self; 3] = [Self::Any, Self::Direct, Self::HubOrDock];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Direct => "Direct",
            Self::HubOrDock => "Hub or dock",
        }
    }

    pub(crate) const fn matches(self, via_hub_or_dock: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Direct => !via_hub_or_dock,
            Self::HubOrDock => via_hub_or_dock,
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    Any,
    Allow,
    Block,
    Reject,
}

impl StatusFilter {
    const ALL: [Self; 4] = [Self::Any, Self::Allow, Self::Block, Self::Reject];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Allow => "Allow",
            Self::Block => "Block",
            Self::Reject => "Reject",
        }
    }

    pub(crate) const fn matches(self, target: Option<AuthorizationTarget>) -> bool {
        match self {
            Self::Any => true,
            Self::Allow => matches!(target, Some(AuthorizationTarget::Allow)),
            Self::Block => matches!(target, Some(AuthorizationTarget::Block)),
            Self::Reject => matches!(target, Some(AuthorizationTarget::Reject)),
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RejectFilter {
    #[default]
    Any,
    Clear,
    Candidate,
    Unknown,
    Pending,
}

impl RejectFilter {
    const ALL: [Self; 5] = [
        Self::Any,
        Self::Clear,
        Self::Candidate,
        Self::Unknown,
        Self::Pending,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Clear => "Clear",
            Self::Candidate => "Candidate",
            Self::Unknown => "Unknown",
            Self::Pending => "Pending",
        }
    }

    pub(crate) const fn matches(self, note: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Clear => matches!(note.as_bytes(), b"clear"),
            Self::Candidate => matches!(note.as_bytes(), b"candidate"),
            Self::Unknown => matches!(note.as_bytes(), b"unknown"),
            Self::Pending => matches!(note.as_bytes(), b"pending"),
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceSort {
    #[default]
    Placement,
    Id,
    Status,
    Device,
    Port,
}

impl DeviceSort {
    const ALL: [Self; 5] = [
        Self::Placement,
        Self::Id,
        Self::Status,
        Self::Device,
        Self::Port,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Placement => "Placement",
            Self::Id => "ID",
            Self::Status => "Status",
            Self::Device => "Device",
            Self::Port => "Port",
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ascending => "Ascending",
            Self::Descending => "Descending",
        }
    }

    const fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementOrder {
    #[default]
    ExternalFirst,
    InternalFirst,
}

impl PlacementOrder {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ExternalFirst => "E first",
            Self::InternalFirst => "I first",
        }
    }

    const fn toggled(self) -> Self {
        match self {
            Self::ExternalFirst => Self::InternalFirst,
            Self::InternalFirst => Self::ExternalFirst,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnPreset {
    #[default]
    Auto,
    Compact,
    Wide,
}

impl ColumnPreset {
    const ALL: [Self; 3] = [Self::Auto, Self::Compact, Self::Wide];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Compact => "Compact",
            Self::Wide => "Wide",
        }
    }

    fn cycle(self, delta: isize) -> Self {
        cycle_values(&Self::ALL, self, delta)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceColumns {
    pub show_id: bool,
    pub show_status: bool,
    pub show_vid: bool,
    pub show_port: bool,
    pub show_reject: bool,
}

impl DeviceColumns {
    pub fn for_width(preset: ColumnPreset, width: u16) -> Self {
        if width < 48 {
            return Self {
                show_id: false,
                show_status: true,
                show_vid: false,
                show_port: false,
                show_reject: false,
            };
        }
        if width < 60 {
            return Self {
                show_id: true,
                show_status: true,
                show_vid: false,
                show_port: false,
                show_reject: true,
            };
        }
        match preset {
            ColumnPreset::Auto => Self {
                show_id: true,
                show_status: true,
                show_vid: width >= 88,
                show_port: true,
                show_reject: true,
            },
            ColumnPreset::Compact => Self {
                show_id: true,
                show_status: true,
                show_vid: false,
                show_port: false,
                show_reject: true,
            },
            ColumnPreset::Wide => Self {
                show_id: true,
                show_status: true,
                show_vid: true,
                show_port: true,
                show_reject: true,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceFilterState {
    pub placement: PlacementFilter,
    pub attachment: AttachmentFilter,
    pub status: StatusFilter,
    pub reject: RejectFilter,
    pub sort: DeviceSort,
    pub direction: SortDirection,
    pub placement_order: PlacementOrder,
    pub columns: ColumnPreset,
}

impl DeviceFilterState {
    pub const ROWS: usize = 7;

    pub const fn filters_active(&self) -> bool {
        !matches!(
            (self.placement, self.attachment, self.status, self.reject),
            (
                PlacementFilter::Any,
                AttachmentFilter::Any,
                StatusFilter::Any,
                RejectFilter::Any
            )
        )
    }

    pub fn clear_filters(&mut self) {
        self.placement = PlacementFilter::Any;
        self.attachment = AttachmentFilter::Any;
        self.status = StatusFilter::Any;
        self.reject = RejectFilter::Any;
    }

    pub fn clear_all(&mut self) {
        *self = Self::default();
    }

    pub fn summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.placement != PlacementFilter::Any {
            parts.push(format!("Place {}", self.placement.short_label()));
        }
        if self.attachment != AttachmentFilter::Any {
            parts.push(self.attachment.label().to_owned());
        }
        if self.status != StatusFilter::Any {
            parts.push(format!("Status {}", self.status.label()));
        }
        if self.reject != RejectFilter::Any {
            parts.push(format!("Reject {}", self.reject.label()));
        }
        if self.sort == DeviceSort::Placement {
            if self.placement_order != PlacementOrder::ExternalFirst {
                parts.push(format!("Order {}", self.placement_order.label()));
            }
        } else {
            parts.push(format!(
                "Sort {} {}",
                self.sort.label(),
                self.direction.label()
            ));
        }
        if self.columns != ColumnPreset::Auto {
            parts.push(format!("Cols {}", self.columns.label()));
        }
        (!parts.is_empty()).then(|| parts.join(" | "))
    }

    pub const fn row_label(row: usize) -> &'static str {
        match row {
            0 => "Placement",
            1 => "Attachment",
            2 => "Status",
            3 => "Reject",
            4 => "Sort",
            5 => "Direction",
            _ => "Columns",
        }
    }

    pub fn row_value(&self, row: usize) -> String {
        match row {
            0 => self.placement.label().to_owned(),
            1 => self.attachment.label().to_owned(),
            2 => self.status.label().to_owned(),
            3 => self.reject.label().to_owned(),
            4 => self.sort.label().to_owned(),
            5 if self.sort == DeviceSort::Placement => self.placement_order.label().to_owned(),
            5 => self.direction.label().to_owned(),
            _ => self.columns.label().to_owned(),
        }
    }

    pub fn cycle_row(&mut self, row: usize, delta: isize) {
        match row {
            0 => self.placement = self.placement.cycle(delta),
            1 => self.attachment = self.attachment.cycle(delta),
            2 => self.status = self.status.cycle(delta),
            3 => self.reject = self.reject.cycle(delta),
            4 => self.sort = self.sort.cycle(delta),
            5 if self.sort == DeviceSort::Placement => {
                if delta != 0 {
                    self.placement_order = self.placement_order.toggled();
                }
            }
            5 => {
                if delta != 0 {
                    self.direction = self.direction.reversed();
                }
            }
            _ => self.columns = self.columns.cycle(delta),
        }
    }
}

pub fn placement_rank(
    exposure: PlacementExposure,
    via_hub_or_dock: bool,
    order: PlacementOrder,
) -> u8 {
    use PlacementExposure::{External, Internal, RootHub, Unknown};
    match (order, exposure, via_hub_or_dock) {
        (_, RootHub, _) => 6,
        (PlacementOrder::ExternalFirst, External, false) => 0,
        (PlacementOrder::ExternalFirst, External, true) => 1,
        (PlacementOrder::ExternalFirst, Unknown, false) => 2,
        (PlacementOrder::ExternalFirst, Unknown, true) => 3,
        (PlacementOrder::ExternalFirst, Internal, true) => 4,
        (PlacementOrder::ExternalFirst, Internal, false) => 5,
        (PlacementOrder::InternalFirst, Internal, false) => 0,
        (PlacementOrder::InternalFirst, Internal, true) => 1,
        (PlacementOrder::InternalFirst, Unknown, false) => 2,
        (PlacementOrder::InternalFirst, Unknown, true) => 3,
        (PlacementOrder::InternalFirst, External, true) => 4,
        (PlacementOrder::InternalFirst, External, false) => 5,
    }
}

#[derive(Debug)]
pub struct DeviceFilterModal {
    pub draft: DeviceFilterState,
    pub row: usize,
}

impl DeviceFilterModal {
    pub fn new(draft: DeviceFilterState) -> Self {
        Self { draft, row: 0 }
    }

    pub fn move_row(&mut self, delta: isize) {
        let rows = DeviceFilterState::ROWS as isize;
        self.row = (self.row as isize + delta).rem_euclid(rows) as usize;
    }

    pub fn cycle_value(&mut self, delta: isize) {
        self.draft.cycle_row(self.row, delta);
    }

    pub fn clear(&mut self) {
        self.draft.clear_all();
    }
}
