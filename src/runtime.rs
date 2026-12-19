use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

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

fn declared_focus(dispatcher: &str, argument: &str) -> Option<WorkspaceId> {
    if dispatcher != "lua" {
        return None;
    }
    let id = argument
        .strip_prefix("hl.dsp.focus({ workspace = \"")?
        .strip_suffix("\" })")?
        .parse()
        .ok()?;
    (focus_expression(id) == argument).then_some(id)
}

#[derive(Debug, Eq, PartialEq)]
pub struct BindingCatalog {
    record_count: usize,
    focus: BTreeMap<WorkspaceId, BTreeSet<String>>,
}

impl BindingCatalog {
    pub fn parse(records: &str) -> Result<Self> {
        let mut entries = BTreeMap::new();
        let mut ambiguous = BTreeSet::new();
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
            let target = declared_focus(dispatcher, argument);
            if let Some(previous) = entries.insert(chord.to_owned(), target) {
                if previous != target {
                    ambiguous.insert(chord.to_owned());
                }
            }
        }
        if record_count == 0 {
            return Err("no Omarchy binding records found");
        }
        let mut focus: BTreeMap<WorkspaceId, BTreeSet<String>> = BTreeMap::new();
        for (chord, target) in entries {
            if let Some(target) = target {
                if !ambiguous.contains(&chord) {
                    focus.entry(target).or_default().insert(chord);
                }
            }
        }
        Ok(Self {
            record_count,
            focus,
        })
    }

    pub fn record_count(&self) -> usize {
        self.record_count
    }

    pub fn supported(&self) -> &BTreeMap<WorkspaceId, BTreeSet<String>> {
        &self.focus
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
}

pub trait Backend {
    fn bindings(&self) -> Result<BindingCatalog>;
    fn snapshot(&self) -> Result<Snapshot>;
    fn dispatch_focus(&self, target: WorkspaceId) -> Result<()>;
}

#[derive(Debug, Eq, PartialEq)]
pub struct Plan {
    pub before: Snapshot,
    pub target: WorkspaceId,
    pub chords: BTreeSet<String>,
}

pub fn plan(backend: &impl Backend, target: WorkspaceId) -> Result<Plan> {
    let catalog = backend.bindings()?;
    let chords = catalog
        .supported()
        .get(&target)
        .ok_or("no unambiguous supported native focus binding for this workspace")?
        .clone();
    Ok(Plan {
        before: backend.snapshot()?,
        target,
        chords,
    })
}

#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    AlreadyFocused,
    Verified,
}

/// A single explicit user-requested action. No retries, batch, input
/// injection or long-running work. The check and compositor dispatch are not
/// atomic; full interruption and lifecycle controls belong to later milestones.
pub fn apply(backend: &impl Backend, target: WorkspaceId) -> Result<Outcome> {
    let proposed = plan(backend, target)?;
    if proposed.before.workspace == target {
        return Ok(Outcome::AlreadyFocused);
    }
    let current = plan(backend, target)?;
    if proposed != current {
        return Err("desktop state or binding changed; action cancelled");
    }
    backend.dispatch_focus(target)?;
    if backend.snapshot()?.workspace == target {
        Ok(Outcome::Verified)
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
        }
    }

    struct Fake {
        catalogs: RefCell<VecDeque<String>>,
        states: RefCell<VecDeque<Snapshot>>,
        calls: Cell<usize>,
        dispatched: Cell<Option<WorkspaceId>>,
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

        fn dispatch_focus(&self, target: WorkspaceId) -> Result<()> {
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
            catalog.supported()[&id("3")],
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
        assert_eq!(BindingCatalog::parse(&records).unwrap().supported()[&id("3")].len(), 2);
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
        assert_eq!(plan(&fake, id("3")).unwrap().target, id("3"));
        assert_eq!(fake.calls.get(), 0);
    }

    #[test]
    fn unsupported_target_and_already_focused_do_not_dispatch() {
        let fake = Fake::new(vec![focus_row("SUPER + 3", "3")], vec![]);
        assert!(apply(&fake, id("4")).is_err());
        assert_eq!(fake.calls.get(), 0);

        let fake = Fake::new(vec![focus_row("SUPER + 3", "3")], vec![snapshot("3", "0x33")]);
        assert_eq!(apply(&fake, id("3")), Ok(Outcome::AlreadyFocused));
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
        assert_eq!(apply(&fake, id("3")), Ok(Outcome::Verified));
        assert_eq!(fake.dispatched.get(), Some(id("3")));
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
}
