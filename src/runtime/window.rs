use super::{ActiveWindow, Backend, Result, WorkspaceId};
use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub(super) const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Up, Self::Down];

    pub fn expression(self) -> &'static str {
        match self {
            Self::Left => r#"hl.dsp.focus({ direction = "l" })"#,
            Self::Right => r#"hl.dsp.focus({ direction = "r" })"#,
            Self::Up => r#"hl.dsp.focus({ direction = "u" })"#,
            Self::Down => r#"hl.dsp.focus({ direction = "d" })"#,
        }
    }
}

impl FromStr for Direction {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self> {
        match text {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            _ => Err("window direction must be left, right, up or down"),
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
        })
    }
}

#[derive(Clone, Eq, PartialEq)]
struct Geometry {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Geometry {
    fn parse(fields: &[&str]) -> Result<Self> {
        let numbers = fields
            .iter()
            .map(|value| value.parse::<i32>().map(i64::from))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| "invalid tiled window geometry")?;
        let [left, top, width, height] = numbers[..] else {
            return Err("invalid tiled window geometry");
        };
        if width <= 0 || height <= 0 {
            return Err("invalid tiled window geometry");
        }
        Ok(Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        })
    }

    fn neighbour(&self, other: &Self, direction: Direction) -> bool {
        let vertical_overlap = self.top.max(other.top) < self.bottom.min(other.bottom);
        let horizontal_overlap = self.left.max(other.left) < self.right.min(other.right);
        match direction {
            Direction::Left => other.right <= self.left && vertical_overlap,
            Direction::Right => other.left >= self.right && vertical_overlap,
            Direction::Up => other.bottom <= self.top && horizontal_overlap,
            Direction::Down => other.top >= self.bottom && horizontal_overlap,
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub(super) struct TiledWindow {
    pub(super) identity: ActiveWindow,
    geometry: Geometry,
}

impl TiledWindow {
    pub(super) fn parse(row: &str) -> Result<Self> {
        let fields: Vec<_> = row.split('\t').collect();
        let [address, workspace, geometry @ ..] = fields.as_slice() else {
            return Err("invalid tiled window state");
        };
        if address.starts_with("0x0") {
            return Err("invalid tiled window address");
        }
        let identity = ActiveWindow::parse(&format!("{address}\t{workspace}"))?
            .ok_or("missing window identity")?;
        Ok(Self {
            identity,
            geometry: Geometry::parse(geometry)?,
        })
    }
}

// Contains ephemeral identities and geometry only. Deliberately no Debug
// implementation, so plans/snapshots cannot accidentally be logged.
#[derive(Clone, Eq, PartialEq)]
pub struct WindowSnapshot {
    workspace: WorkspaceId,
    monitor: String,
    monitor_id: u32,
    layout: String,
    focused: ActiveWindow,
    windows: [TiledWindow; 2],
}

impl WindowSnapshot {
    /// The adapter must reject unsupported topology before passing filtered rows.
    /// Each row contains only address, workspace ID, x, y, width and height.
    pub(crate) fn parse(
        workspace: WorkspaceId,
        monitor: String,
        monitor_id: u32,
        layout: String,
        active: &str,
        clients: &str,
    ) -> Result<Self> {
        let active = TiledWindow::parse(active)?;
        let mut windows = clients
            .lines()
            .map(TiledWindow::parse)
            .collect::<Result<Vec<_>>>()?;
        if windows.len() != 2 {
            return Err("window navigation requires exactly two eligible tiled windows");
        }
        windows.sort_by(|a, b| a.identity.address.cmp(&b.identity.address));
        let [first, second]: [TiledWindow; 2] = windows
            .try_into()
            .map_err(|_| "invalid tiled window count")?;
        if first.identity == second.identity
            || first.identity.workspace != workspace
            || second.identity.workspace != workspace
            || (active != first && active != second)
        {
            return Err("inconsistent active window or tiled window identities");
        }
        Ok(Self {
            workspace,
            monitor,
            monitor_id,
            layout,
            focused: active.identity,
            windows: [first, second],
        })
    }

    fn target(&self, direction: Direction) -> Result<ActiveWindow> {
        let [first, second] = &self.windows;
        let (source, neighbour) = if first.identity == self.focused {
            (first, second)
        } else {
            (second, first)
        };
        if !source.geometry.neighbour(&neighbour.geometry, direction) {
            return Err("no unambiguous tiled neighbour in this direction");
        }
        Ok(neighbour.identity.clone())
    }
}

pub trait WindowBackend: Backend {
    fn window_snapshot(&self) -> Result<WindowSnapshot>;
    fn dispatch_window(&self, direction: Direction) -> Result<()>;
}

#[derive(Eq, PartialEq)]
pub struct WindowPlan {
    before: WindowSnapshot,
    expected: ActiveWindow,
    pub direction: Direction,
    pub chords: BTreeSet<String>,
}

pub fn plan_window(backend: &impl WindowBackend, direction: Direction) -> Result<WindowPlan> {
    let catalog = backend.bindings()?;
    let chords = catalog
        .directions()
        .get(&direction)
        .ok_or("no unambiguous supported native binding for this direction")?;
    let before = backend.window_snapshot()?;
    let expected = before.target(direction)?;
    Ok(WindowPlan {
        before,
        expected,
        direction,
        chords: chords.clone(),
    })
}

pub fn apply_window(backend: &impl WindowBackend, direction: Direction) -> Result<()> {
    let proposed = plan_window(backend, direction)?;
    let current = plan_window(backend, direction)?;
    if proposed != current {
        return Err("desktop state or binding changed; action cancelled");
    }
    backend.dispatch_window(current.direction)?;
    let after = backend
        .window_snapshot()
        .map_err(|_| "window change could not be verified; no retry was attempted")?;
    let mut expected = current.before;
    expected.focused = current.expected;
    if after != expected {
        return Err("window change could not be verified; no retry was attempted");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{BindingCatalog, FocusTarget, Snapshot};
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    const FIRST: &str = "0x11\t1\t0\t0\t100\t100";
    const SECOND: &str = "0x22\t1\t110\t0\t100\t100";
    const BELOW: &str = "0x22\t1\t0\t110\t100\t100";

    fn snapshot(active: &str, rows: &str) -> Result<WindowSnapshot> {
        WindowSnapshot::parse(
            "1".parse().unwrap(),
            "fixture-monitor".into(),
            0,
            "dwindle".into(),
            active,
            rows,
        )
    }

    fn pair(first: &str, second: &str) -> String {
        format!("{first}\n{second}")
    }

    fn record(chord: &str, direction: Direction) -> String {
        format!("{chord} → fixture label\tlua\t{}\n", direction.expression())
    }

    #[test]
    fn directional_bindings_are_exact_and_remapped() {
        let mut records = String::new();
        for (index, direction) in Direction::ALL.into_iter().enumerate() {
            records += &record(&format!("ALT + F{index}"), direction);
        }
        records += "SUPER + A → fake\tlua\thl.dsp.focus({ direction = \"l\" }); other()\n";
        records += "SUPER + B → fake\texec\thl.dsp.focus({ direction = \"l\" })\n";
        records += "SUPER + C → fake\tlua\thl.dsp.focus({ direction = \"left\" })\n";
        let catalog = BindingCatalog::parse(&records).unwrap();
        for (index, direction) in Direction::ALL.into_iter().enumerate() {
            assert_eq!(
                catalog.directions()[&direction],
                BTreeSet::from([format!("ALT + F{index}")])
            );
            assert_eq!(direction.to_string().parse(), Ok(direction));
        }
        for invalid in ["l", "LEFT", "left;anything", "left down", ""] {
            assert!(invalid.parse::<Direction>().is_err());
        }
    }

    #[test]
    fn conflicts_with_other_actions_and_compound_chords_are_rejected() {
        let left = record("ALT + A", Direction::Left);
        for conflicting in [
            record("ALT + A", Direction::Right),
            "ALT + A → fixture\texec\tother\n".into(),
            "ALT + A → fixture\tlua\to.workspaces.focus(1)\n".into(),
            "ALT + A / ALT + B → fixture\texec\tother\n".into(),
        ] {
            let catalog = BindingCatalog::parse(&(left.clone() + &conflicting)).unwrap();
            assert!(!catalog.directions().contains_key(&Direction::Left));
        }
        for chord in ["ALT + A / ALT + B", "ALT + A, ALT + B", "ALT + A&B"] {
            let combined = record(chord, Direction::Left);
            assert!(
                BindingCatalog::parse(&combined)
                    .unwrap()
                    .directions()
                    .is_empty()
            );
        }
        let duplicate = left.clone() + &left + &record("ALT + B", Direction::Left);
        assert_eq!(
            BindingCatalog::parse(&duplicate).unwrap().directions()[&Direction::Left].len(),
            2
        );
    }

    #[test]
    fn selects_all_four_directions_and_rejects_diagonal_or_overlapping_geometry() {
        let horizontal = pair(FIRST, SECOND);
        let vertical = pair(FIRST, BELOW);
        for (active, rows, direction, target) in [
            (FIRST, &horizontal, Direction::Right, "0x22"),
            (SECOND, &horizontal, Direction::Left, "0x11"),
            (FIRST, &vertical, Direction::Down, "0x22"),
            (BELOW, &vertical, Direction::Up, "0x11"),
        ] {
            assert_eq!(
                snapshot(active, rows)
                    .unwrap()
                    .target(direction)
                    .unwrap()
                    .address,
                target
            );
        }
        for other in [
            "0x22\t1\t110\t110\t100\t100",
            "0x22\t1\t50\t0\t100\t100",
            "0x22\t1\t110\t100\t100\t100",
        ] {
            let state = snapshot(FIRST, &pair(FIRST, other)).unwrap();
            assert!(
                Direction::ALL
                    .iter()
                    .all(|direction| state.target(*direction).is_err())
            );
        }
        assert!(
            snapshot(FIRST, &horizontal)
                .unwrap()
                .target(Direction::Left)
                .is_err()
        );
    }

    #[test]
    fn rejects_invalid_counts_identity_workspace_or_geometry() {
        for rows in [
            FIRST.to_owned(),
            pair(FIRST, FIRST),
            pair(FIRST, "0x22\t2\t110\t0\t100\t100"),
            pair(FIRST, "0x22\t1\t110\t0\t0\t100"),
            pair(FIRST, "0x22\t1\t110\t0\t100.5\t100"),
            pair(FIRST, "invalid\t1\t110\t0\t100\t100"),
            pair(FIRST, "0x011\t1\t110\t0\t100\t100"),
            format!("{FIRST}\n{SECOND}\n0x33\t1\t220\t0\t100\t100"),
        ] {
            assert!(snapshot(FIRST, &rows).is_err());
        }
        assert!(snapshot("0x33\t1\t0\t0\t100\t100", &pair(FIRST, SECOND)).is_err());
        assert!(snapshot("0x11\t1\t1\t0\t100\t100", &pair(FIRST, SECOND)).is_err());
    }

    struct Fake {
        bindings: RefCell<VecDeque<String>>,
        states: RefCell<VecDeque<Result<WindowSnapshot>>>,
        calls: Cell<Vec<Direction>>,
        dispatch_error: bool,
    }

    impl Fake {
        fn new(states: Vec<Result<WindowSnapshot>>) -> Self {
            let row = record("ALT + R", Direction::Right);
            Self {
                bindings: RefCell::new(vec![row.clone(), row].into()),
                states: RefCell::new(states.into()),
                calls: Cell::new(Vec::new()),
                dispatch_error: false,
            }
        }
    }

    impl Backend for Fake {
        fn bindings(&self) -> Result<BindingCatalog> {
            BindingCatalog::parse(
                &self
                    .bindings
                    .borrow_mut()
                    .pop_front()
                    .ok_or("missing test bindings")?,
            )
        }

        fn snapshot(&self) -> Result<Snapshot> {
            panic!("unexpected workspace snapshot")
        }

        fn slot_target_exists_locally(&self, _: WorkspaceId, _: &str) -> Result<bool> {
            panic!("unexpected workspace lookup")
        }

        fn dispatch_focus(&self, _: FocusTarget) -> Result<()> {
            panic!("unexpected workspace dispatch")
        }
    }

    impl WindowBackend for Fake {
        fn window_snapshot(&self) -> Result<WindowSnapshot> {
            self.states
                .borrow_mut()
                .pop_front()
                .expect("unexpected snapshot query")
        }

        fn dispatch_window(&self, direction: Direction) -> Result<()> {
            let mut calls = self.calls.take();
            calls.push(direction);
            self.calls.set(calls);
            if self.dispatch_error {
                Err("fixture dispatch failure")
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn planning_is_read_only_and_changes_cancel_without_dispatch() {
        let rows = pair(FIRST, SECOND);
        let before = snapshot(FIRST, &rows).unwrap();
        let missing = Fake::new(vec![]);
        assert!(apply_window(&missing, Direction::Left).is_err());
        assert!(missing.calls.take().is_empty());
        let fake = Fake::new(vec![Ok(before.clone())]);
        assert!(plan_window(&fake, Direction::Right).is_ok());
        assert!(fake.calls.take().is_empty());

        let changed_geometry = snapshot(FIRST, &pair(FIRST, "0x22\t1\t120\t0\t100\t100")).unwrap();
        let changed_focus = snapshot(SECOND, &rows).unwrap();
        let changed_target = snapshot(FIRST, &pair(FIRST, "0x33\t1\t110\t0\t100\t100")).unwrap();
        let mut changed_monitor = before.clone();
        changed_monitor.monitor_id = 2;
        for changed in [
            changed_geometry,
            changed_focus,
            changed_target,
            changed_monitor,
        ] {
            let fake = Fake::new(vec![Ok(before.clone()), Ok(changed)]);
            assert!(apply_window(&fake, Direction::Right).is_err());
            assert!(fake.calls.take().is_empty());
        }
        let fake = Fake::new(vec![Ok(before.clone()), Ok(before)]);
        fake.bindings.borrow_mut()[1] = record("SUPER + R", Direction::Right);
        assert!(apply_window(&fake, Direction::Right).is_err());
        assert!(fake.calls.take().is_empty());
    }

    #[test]
    fn dispatch_once_and_requires_exact_postcondition() {
        let rows = pair(FIRST, SECOND);
        let before = snapshot(FIRST, &rows).unwrap();
        // Client enumeration order is irrelevant to snapshot equality.
        let after = snapshot(SECOND, &pair(SECOND, FIRST)).unwrap();
        let mut wrong_monitor = after.clone();
        wrong_monitor.monitor_id = 5;
        for (post, verified) in [
            (Ok(after), true),
            (Ok(before.clone()), false),
            (Ok(wrong_monitor), false),
            (Err("query failed"), false),
        ] {
            let fake = Fake::new(vec![Ok(before.clone()), Ok(before.clone()), post]);
            assert_eq!(apply_window(&fake, Direction::Right).is_ok(), verified);
            assert_eq!(fake.calls.take(), vec![Direction::Right]);
        }

        let mut fake = Fake::new(vec![Ok(before.clone()), Ok(before)]);
        fake.dispatch_error = true;
        assert!(apply_window(&fake, Direction::Right).is_err());
        assert_eq!(fake.calls.take(), vec![Direction::Right]);
    }
}
