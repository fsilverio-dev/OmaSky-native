use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

mod movement;
mod window;
pub use movement::{EmptyWorkspace, MoveBackend, MovePlan, MoveSnapshot, apply_move, plan_move};
pub use window::{Direction, WindowBackend, WindowPlan, WindowSnapshot, apply_window, plan_window};

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WorkspaceId(u32);

impl FromStr for WorkspaceId {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self> {
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("workspace must be a canonical positive decimal ID");
        }
        let id = text.parse::<u32>().map_err(|_| "invalid workspace ID")?;
        if id == 0 || id > i32::MAX as u32 || id.to_string() != text {
            return Err("workspace must be a canonical positive decimal ID");
        }
        Ok(Self(id))
    }
}

impl fmt::Display for WorkspaceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

// This expression is reconstructed from a validated integer. It is never
// taken from a keybinding, a model response, or a caller-supplied Lua string.
pub fn focus_expression(target: WorkspaceId) -> String {
    format!("hl.dsp.focus({{ workspace = \"{target}\" }})")
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WorkspaceSlot(WorkspaceId);

impl FromStr for WorkspaceSlot {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self> {
        let id: WorkspaceId = text.parse()?;
        if id.0 > 10 {
            return Err("Omarchy workspace slot must be in 1..=10");
        }
        Ok(Self(id))
    }
}

impl fmt::Display for WorkspaceSlot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl WorkspaceSlot {
    pub fn move_expression(self) -> String {
        format!("o.workspaces.move_window({self})")
    }

    fn resolve(self, workspace: WorkspaceId, monitor_block: Option<u32>) -> Result<WorkspaceId> {
        let block = monitor_block.ok_or("focused monitor workspace block unavailable")?;
        if (workspace.0 - 1) / 10 != block {
            return Err("active workspace is outside its monitor block");
        }
        block
            .checked_mul(10)
            .and_then(|base| base.checked_add((self.0).0))
            .filter(|id| *id <= i32::MAX as u32)
            .map(WorkspaceId)
            .ok_or("invalid monitor workspace block")
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FocusTarget {
    Absolute(WorkspaceId),
    Slot(WorkspaceSlot),
}

impl FocusTarget {
    pub fn expression(self) -> String {
        match self {
            Self::Absolute(id) => focus_expression(id),
            Self::Slot(slot) => format!("o.workspaces.focus({})", slot.0),
        }
    }

    fn number(self) -> WorkspaceId {
        match self {
            Self::Absolute(id) => id,
            Self::Slot(slot) => slot.0,
        }
    }
}

impl fmt::Display for FocusTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Absolute(id) => write!(formatter, "Workspace {id}"),
            Self::Slot(slot) => write!(formatter, "Workspace slot {}", slot.0),
        }
    }
}

fn declared_focus(dispatcher: &str, argument: &str) -> Option<FocusTarget> {
    if dispatcher != "lua" {
        return None;
    }
    let target = if let Some(slot) = argument
        .strip_prefix("o.workspaces.focus(")
        .and_then(|text| text.strip_suffix(')'))
    {
        FocusTarget::Slot(slot.parse().ok()?)
    } else {
        let id = argument
            .strip_prefix("hl.dsp.focus({ workspace = \"")?
            .strip_suffix("\" })")?
            .parse()
            .ok()?;
        FocusTarget::Absolute(id)
    };
    (target.expression() == argument).then_some(target)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BindingAction {
    Workspace(FocusTarget),
    Window(Direction),
    Move(WorkspaceSlot),
}

fn declared_action(dispatcher: &str, argument: &str) -> Option<BindingAction> {
    if dispatcher != "lua" {
        return None;
    }
    if let Some(slot) = argument
        .strip_prefix("o.workspaces.move_window(")
        .and_then(|text| text.strip_suffix(')'))
        .and_then(|text| text.parse::<WorkspaceSlot>().ok())
    {
        return (slot.move_expression() == argument).then_some(BindingAction::Move(slot));
    }
    Direction::ALL
        .into_iter()
        .find(|direction| direction.expression() == argument)
        .map(BindingAction::Window)
        .or_else(|| declared_focus(dispatcher, argument).map(BindingAction::Workspace))
}

// A window action record must describe a single chord. Omarchy formats a
// chord as optional modifiers followed by one key, and joins alternatives
// with " / ". Keep the key and modifiers dynamic.
fn single_chord(chord: &str) -> bool {
    let (modifiers, key) = chord.rsplit_once(" + ").unwrap_or(("", chord));
    !modifiers.contains(['+', '/', ',', '&'])
        && !key.is_empty()
        && !key.chars().any(char::is_whitespace)
        && (key.chars().count() == 1 || !key.contains(['+', '/', ',', '&']))
}

#[derive(Debug, Eq, PartialEq)]
pub struct BindingCatalog {
    record_count: usize,
    focus: BTreeMap<FocusTarget, BTreeSet<String>>,
    directions: BTreeMap<Direction, BTreeSet<String>>,
    moves: BTreeMap<WorkspaceSlot, BTreeSet<String>>,
}

impl BindingCatalog {
    pub fn parse(records: &str) -> Result<Self> {
        let mut entries = BTreeMap::new();
        let mut ambiguous = BTreeSet::new();
        let mut individual = BTreeMap::new();
        let mut ambiguous_individual = BTreeSet::new();
        let mut record_count = 0;
        for line in records.lines().filter(|line| !line.trim().is_empty()) {
            let mut fields = line.splitn(3, '\t');
            let display = fields.next().ok_or("invalid binding record")?;
            let dispatcher = fields.next().ok_or("invalid binding record")?;
            let argument = fields.next().ok_or("invalid binding record")?;
            let (chord, _) = display.split_once(" → ").ok_or("invalid binding display")?;
            let chord = chord.trim();
            if chord.is_empty() || chord.chars().any(char::is_control) {
                return Err("invalid binding chord");
            }
            record_count += 1;
            let target = declared_action(dispatcher, argument);
            // Omarchy may combine alternative chords into one display row.
            // Check each constituent for collisions with a window action row.
            for member in chord.split(" / ").map(str::trim) {
                if let Some(previous) = individual.insert(member.to_owned(), target) {
                    if previous != target {
                        ambiguous_individual.insert(member.to_owned());
                    }
                }
            }
            if let Some(previous) = entries.insert(chord.to_owned(), target) {
                if previous != target {
                    ambiguous.insert(chord.to_owned());
                }
            }
        }
        if record_count == 0 {
            return Err("no Omarchy binding records found");
        }
        let mut focus: BTreeMap<FocusTarget, BTreeSet<String>> = BTreeMap::new();
        let mut directions: BTreeMap<Direction, BTreeSet<String>> = BTreeMap::new();
        let mut moves: BTreeMap<WorkspaceSlot, BTreeSet<String>> = BTreeMap::new();
        for (chord, target) in entries {
            if ambiguous.contains(&chord) {
                continue;
            }
            match target {
                Some(BindingAction::Workspace(target)) => {
                    focus.entry(target).or_default().insert(chord);
                }
                Some(BindingAction::Window(direction))
                    if single_chord(&chord) && !ambiguous_individual.contains(&chord) =>
                {
                    directions.entry(direction).or_default().insert(chord);
                }
                Some(BindingAction::Move(slot))
                    if single_chord(&chord) && !ambiguous_individual.contains(&chord) =>
                {
                    moves.entry(slot).or_default().insert(chord);
                }
                _ => {}
            }
        }
        Ok(Self {
            record_count,
            focus,
            directions,
            moves,
        })
    }

    pub fn record_count(&self) -> usize {
        self.record_count
    }

    pub fn supported(&self) -> &BTreeMap<FocusTarget, BTreeSet<String>> {
        &self.focus
    }

    pub fn directions(&self) -> &BTreeMap<Direction, BTreeSet<String>> {
        &self.directions
    }

    pub fn moves(&self) -> &BTreeMap<WorkspaceSlot, BTreeSet<String>> {
        &self.moves
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveWindow {
    address: String,
    pub workspace: WorkspaceId,
}

impl ActiveWindow {
    pub fn parse(text: &str) -> Result<Option<Self>> {
        if text == "none" {
            return Ok(None);
        }
        let (address, workspace) = text.split_once('\t').ok_or("invalid window state")?;
        let hex = address.strip_prefix("0x").ok_or("invalid window address")?;
        if hex.is_empty()
            || hex.len() > 16
            || !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
            || hex.bytes().all(|byte| byte == b'0')
        {
            return Err("invalid window address");
        }
        Ok(Some(Self {
            address: address.to_ascii_lowercase(),
            workspace: workspace.parse()?,
        }))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub workspace: WorkspaceId,
    pub window: Option<ActiveWindow>,
    // Connector and persistent Omarchy block, not the physical display identity.
    pub monitor: String,
    pub monitor_block: Option<u32>,
}

pub trait Backend {
    fn bindings(&self) -> Result<BindingCatalog>;
    fn snapshot(&self) -> Result<Snapshot>;
    // Returns true for an existing local target, false for an absent target;
    // rejects a target on another monitor (the native helper could reclaim it).
    fn slot_target_exists_locally(&self, target: WorkspaceId, monitor: &str) -> Result<bool>;
    fn dispatch_focus(&self, target: FocusTarget) -> Result<()>;
}

#[derive(Debug, Eq, PartialEq)]
pub struct Plan {
    pub before: Snapshot,
    pub target: FocusTarget,
    pub expected_workspace: WorkspaceId,
    pub chords: BTreeSet<String>,
    slot_target_exists: Option<bool>,
}

pub fn plan(backend: &impl Backend, requested: WorkspaceId) -> Result<Plan> {
    let catalog = backend.bindings()?;
    let mut candidates = catalog
        .supported()
        .iter()
        .filter(|(target, _)| target.number() == requested);
    let (&target, chords) = candidates
        .next()
        .ok_or("no unambiguous supported native focus binding for this workspace")?;
    if candidates.next().is_some() {
        return Err("absolute and monitor-relative bindings conflict for this workspace");
    }
    let before = backend.snapshot()?;
    let (expected_workspace, slot_target_exists) = match target {
        FocusTarget::Absolute(id) => (id, None),
        FocusTarget::Slot(slot) => {
            let id = slot.resolve(before.workspace, before.monitor_block)?;
            let exists = backend.slot_target_exists_locally(id, &before.monitor)?;
            (id, Some(exists))
        }
    };
    Ok(Plan {
        before,
        target,
        expected_workspace,
        chords: chords.clone(),
        slot_target_exists,
    })
}

#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    AlreadyFocused(WorkspaceId),
    Verified(WorkspaceId),
}

/// A single explicit user-requested action. No retries, batch, input
/// injection or long-running work. The check and compositor dispatch are not
/// atomic; full interruption and lifecycle controls belong to later milestones.
pub fn apply(backend: &impl Backend, target: WorkspaceId) -> Result<Outcome> {
    let proposed = plan(backend, target)?;
    let expected = proposed.expected_workspace;
    if proposed.before.workspace == expected {
        return Ok(Outcome::AlreadyFocused(expected));
    }
    let current = plan(backend, target)?;
    if proposed != current {
        return Err("desktop state or binding changed; action cancelled");
    }
    backend.dispatch_focus(current.target)?;
    let after = backend.snapshot()?;
    let monitor_verified = match current.target {
        FocusTarget::Absolute(_) => true,
        FocusTarget::Slot(_) => {
            after.monitor == current.before.monitor
                && after.monitor_block == current.before.monitor_block
        }
    };
    if after.workspace == expected && monitor_verified {
        Ok(Outcome::Verified(expected))
    } else {
        Err("workspace change could not be verified; no retry was attempted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    fn id(text: &str) -> WorkspaceId {
        text.parse().unwrap()
    }

    fn row(chord: &str, dispatcher: &str, argument: &str) -> String {
        format!("{chord} → An arbitrary localized label\t{dispatcher}\t{argument}\n")
    }

    fn focus_row(chord: &str, target: &str) -> String {
        row(chord, "lua", &focus_expression(id(target)))
    }

    fn snapshot(workspace: &str, address: &str) -> Snapshot {
        Snapshot {
            workspace: id(workspace),
            window: ActiveWindow::parse(&format!("{address}\t{workspace}")).unwrap(),
            monitor: "eDP-1".to_owned(),
            monitor_block: None,
        }
    }

    struct Fake {
        catalogs: RefCell<VecDeque<String>>,
        states: RefCell<VecDeque<Snapshot>>,
        calls: Cell<usize>,
        dispatched: Cell<Option<FocusTarget>>,
        fail_dispatch: bool,
    }

    impl Fake {
        fn new(catalogs: Vec<String>, states: Vec<Snapshot>) -> Self {
            Self {
                catalogs: RefCell::new(catalogs.into()),
                states: RefCell::new(states.into()),
                calls: Cell::new(0),
                dispatched: Cell::new(None),
                fail_dispatch: false,
            }
        }
    }

    impl Backend for Fake {
        fn bindings(&self) -> Result<BindingCatalog> {
            let next = self
                .catalogs
                .borrow_mut()
                .pop_front()
                .ok_or("missing fixture bindings")?;
            BindingCatalog::parse(&next)
        }

        fn snapshot(&self) -> Result<Snapshot> {
            self.states
                .borrow_mut()
                .pop_front()
                .ok_or("missing fixture snapshot")
        }

        fn slot_target_exists_locally(&self, _target: WorkspaceId, _monitor: &str) -> Result<bool> {
            Ok(true)
        }

        fn dispatch_focus(&self, target: FocusTarget) -> Result<()> {
            self.calls.set(self.calls.get() + 1);
            self.dispatched.set(Some(target));
            if self.fail_dispatch {
                Err("fixture dispatch failed")
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn workspace_ids_cannot_inject_lua_or_select_special_workspaces() {
        for bad in ["0", "-1", "+3", "03", "3;exit", "3\")", "special:foo", "2147483648", ""] {
            assert!(bad.parse::<WorkspaceId>().is_err(), "{bad}");
        }
        assert_eq!(focus_expression(id("3")), "hl.dsp.focus({ workspace = \"3\" })");
    }

    #[test]
    fn discovers_remap_by_exact_metadata_not_description() {
        let records = focus_row("SUPER ALT + 9", "3")
            + &row("SUPER + 3", "exec", "unrelated-command")
            + &row("SUPER + P", "lua", "hl.dsp.focus({ workspace = \"3\" }); other()");
        let catalog = BindingCatalog::parse(&records).unwrap();
        assert_eq!(catalog.record_count(), 3);
        assert_eq!(
            catalog.supported()[&FocusTarget::Absolute(id("3"))],
            BTreeSet::from(["SUPER ALT + 9".to_owned()])
        );
    }

    #[test]
    fn malformed_and_ambiguous_binding_records_are_not_executable() {
        assert!(BindingCatalog::parse("not a record").is_err());
        assert!(BindingCatalog::parse("").is_err());
        assert!(BindingCatalog::parse(&focus_row("SUPER + \u{1b}3", "3")).is_err());
        let records = focus_row("SUPER + 3", "3") + &row("SUPER + 3", "exec", "another");
        assert!(BindingCatalog::parse(&records).unwrap().supported().is_empty());
    }

    #[test]
    fn repeated_equivalent_bindings_are_not_ambiguous() {
        let records = focus_row("SUPER + 3", "3")
            + &focus_row("SUPER + 3", "3")
            + &focus_row("SUPER ALT + 3", "3");
        assert_eq!(
            BindingCatalog::parse(&records).unwrap().supported()[&FocusTarget::Absolute(id("3"))].len(),
            2
        );
    }

    #[test]
    fn accepts_no_window_and_validates_identifiers() {
        assert_eq!(ActiveWindow::parse("none").unwrap(), None);
        for bad in ["0x0\t3", "0x1\t-1", "0x1;abc\t1", "0x1\t1\t2", "0x1"] {
            assert!(ActiveWindow::parse(bad).is_err());
        }
    }

    #[test]
    fn planning_never_dispatches() {
        let fake = Fake::new(
            vec![focus_row("SUPER ALT + 9", "3")],
            vec![snapshot("1", "0x11")],
        );
        assert_eq!(
            plan(&fake, id("3")).unwrap().target,
            FocusTarget::Absolute(id("3"))
        );
        assert_eq!(fake.calls.get(), 0);
    }

    #[test]
    fn unsupported_target_and_already_focused_do_not_dispatch() {
        let fake = Fake::new(vec![focus_row("SUPER + 3", "3")], vec![]);
        assert!(apply(&fake, id("4")).is_err());
        assert_eq!(fake.calls.get(), 0);

        let fake = Fake::new(vec![focus_row("SUPER + 3", "3")], vec![snapshot("3", "0x33")]);
        assert_eq!(apply(&fake, id("3")), Ok(Outcome::AlreadyFocused(id("3"))));
        assert_eq!(fake.calls.get(), 0);
    }

    #[test]
    fn changed_focus_or_binding_cancels_before_dispatch() {
        let records = focus_row("SUPER + 3", "3");
        let fake = Fake::new(
            vec![records.clone(), records.clone()],
            vec![snapshot("1", "0x11"), snapshot("1", "0x12")],
        );
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 0);

        let fake = Fake::new(
            vec![records, focus_row("SUPER ALT + 3", "3")],
            vec![snapshot("1", "0x11"), snapshot("1", "0x11")],
        );
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 0);
    }

    #[test]
    fn dispatches_one_typed_target_and_requires_verified_result() {
        let records = focus_row("SUPER + 3", "3");
        let before = snapshot("1", "0x11");
        let fake = Fake::new(
            vec![records.clone(), records.clone()],
            vec![before.clone(), before.clone(), snapshot("3", "0x33")],
        );
        assert_eq!(apply(&fake, id("3")), Ok(Outcome::Verified(id("3"))));
        assert_eq!(fake.dispatched.get(), Some(FocusTarget::Absolute(id("3"))));
        assert_eq!(fake.calls.get(), 1);

        let fake = Fake::new(
            vec![records.clone(), records.clone()],
            vec![before.clone(), before.clone(), before.clone()],
        );
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 1);

        let mut fake = Fake::new(vec![records.clone(), records], vec![before.clone(), before]);
        fake.fail_dispatch = true;
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 1);
    }

    fn slot_snapshot(workspace: &str, block: Option<u32>) -> Snapshot {
        let mut state = snapshot(workspace, "0x11");
        state.monitor = "DP-1".to_owned();
        state.monitor_block = block;
        state
    }

    #[test]
    fn recognizes_only_canonical_omarchy_slots() {
        let mut records = row("SUPER + 0", "lua", "o.workspaces.focus(10)")
            + &row("SUPER ALT + 3", "lua", "o.workspaces.focus(3)");
        for (n, bad) in ["0", "11", "03", "3, \"DP-1\"", "3); other("].iter().enumerate() {
            records += &row(&format!("SUPER + {n}"), "lua", &format!("o.workspaces.focus({bad})"));
        }
        let catalog = BindingCatalog::parse(&records).unwrap();
        // The conflicting SUPER + 0 is not authority for either action.
        assert_eq!(catalog.supported().len(), 1);
        assert_eq!(
            catalog.supported()[&FocusTarget::Slot("3".parse().unwrap())],
            BTreeSet::from(["SUPER ALT + 3".to_owned()])
        );
        let tenth =
            BindingCatalog::parse(&row("SUPER + 0", "lua", "o.workspaces.focus(10)")).unwrap();
        assert!(tenth.supported().contains_key(&FocusTarget::Slot("10".parse().unwrap())));
    }

    #[test]
    fn resolves_monitor_relative_targets_and_verifies_absolute_workspace() {
        let records = row("SUPER + 3", "lua", "o.workspaces.focus(3)");
        let before = slot_snapshot("11", Some(1));
        let fake = Fake::new(
            vec![records.clone(), records.clone(), records.clone()],
            vec![before.clone(), before.clone(), before.clone(), slot_snapshot("13", Some(1))],
        );
        let proposed = plan(&fake, id("3")).unwrap();
        assert_eq!(proposed.expected_workspace, id("13"));
        assert_eq!(fake.calls.get(), 0);
        assert_eq!(apply(&fake, id("3")), Ok(Outcome::Verified(id("13"))));
        assert_eq!(
            fake.dispatched.get(),
            Some(FocusTarget::Slot("3".parse().unwrap()))
        );
        assert_eq!(fake.calls.get(), 1);
    }

    #[test]
    fn refuses_missing_or_inconsistent_mapping_and_mixed_semantics() {
        let records = row("SUPER + 3", "lua", "o.workspaces.focus(3)");
        for state in [slot_snapshot("11", None), slot_snapshot("11", Some(0))] {
            let fake = Fake::new(vec![records.clone()], vec![state]);
            assert!(apply(&fake, id("3")).is_err());
            assert_eq!(fake.calls.get(), 0);
        }
        let fake = Fake::new(
            vec![records + &focus_row("SUPER ALT + 3", "3")],
            vec![],
        );
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 0);
    }

    #[test]
    fn slot_mapping_change_cancels_and_wrong_monitor_cannot_verify() {
        let records = row("SUPER + 3", "lua", "o.workspaces.focus(3)");
        let before = slot_snapshot("11", Some(1));
        let mut changed = before.clone();
        changed.monitor = "DP-2".to_owned();
        let fake = Fake::new(vec![records.clone(), records.clone()], vec![before.clone(), changed]);
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 0);
        let mut wrong = slot_snapshot("13", Some(1));
        wrong.monitor = "DP-2".to_owned();
        let fake = Fake::new(vec![records.clone(), records], vec![before.clone(), before, wrong]);
        assert!(apply(&fake, id("3")).is_err());
        assert_eq!(fake.calls.get(), 1);
    }
}
