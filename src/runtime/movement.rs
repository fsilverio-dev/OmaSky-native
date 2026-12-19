use super::{Backend, Result, WorkspaceId, WorkspaceSlot, window::TiledWindow};
use std::collections::BTreeSet;

// Source window identity is ephemeral. The snapshots deliberately have no
// Debug implementation to avoid exposing addresses or geometry.
#[derive(Eq, PartialEq)]
pub struct MoveSnapshot {
    workspace: WorkspaceId,
    monitor: String,
    monitor_id: u32,
    monitor_block: Option<u32>,
    layout: String,
    source: TiledWindow,
}

impl MoveSnapshot {
    pub(crate) fn parse(
        workspace: WorkspaceId,
        monitor: String,
        monitor_id: u32,
        monitor_block: Option<u32>,
        layout: String,
        active: &str,
        clients: &str,
    ) -> Result<Self> {
        let source = TiledWindow::parse(active)?;
        let client = TiledWindow::parse(clients)?;
        if client != source || source.identity.workspace != workspace {
            return Err("inconsistent active window and sole tiled client");
        }
        Ok(Self {
            workspace,
            monitor,
            monitor_id,
            monitor_block,
            layout,
            source,
        })
    }
}

#[derive(Eq, PartialEq)]
pub enum EmptyWorkspace {
    Absent,
    Present { layout: String },
}

pub trait MoveBackend: Backend {
    fn move_snapshot(&self) -> Result<MoveSnapshot>;
    fn empty_workspace(
        &self,
        target: WorkspaceId,
        monitor: &str,
        monitor_id: u32,
        active: WorkspaceId,
    ) -> Result<EmptyWorkspace>;
    fn dispatch_move(&self, slot: WorkspaceSlot) -> Result<()>;
}

#[derive(Eq, PartialEq)]
pub struct MovePlan {
    source: MoveSnapshot,
    destination: EmptyWorkspace,
    pub slot: WorkspaceSlot,
    pub expected_workspace: WorkspaceId,
    pub chords: BTreeSet<String>,
}

pub fn plan_move(backend: &impl MoveBackend, slot: WorkspaceSlot) -> Result<MovePlan> {
    let catalog = backend.bindings()?;
    let chords = catalog
        .moves()
        .get(&slot)
        .ok_or("no unambiguous supported native move-and-follow binding for this slot")?;
    let source = backend.move_snapshot()?;
    let expected_workspace = slot.resolve(source.workspace, source.monitor_block)?;
    if source.workspace == expected_workspace {
        return Err("source and destination workspace are the same");
    }
    let destination = backend.empty_workspace(
        expected_workspace,
        &source.monitor,
        source.monitor_id,
        source.workspace,
    )?;
    Ok(MovePlan {
        source,
        destination,
        slot,
        expected_workspace,
        chords: chords.clone(),
    })
}

pub fn apply_move(backend: &impl MoveBackend, slot: WorkspaceSlot) -> Result<WorkspaceId> {
    let proposed = plan_move(backend, slot)?;
    let current = plan_move(backend, slot)?;
    if proposed != current {
        return Err("move source, destination or binding changed; action cancelled");
    }
    backend.dispatch_move(current.slot)?;
    const UNVERIFIED: &str = "window move could not be verified; no retry was attempted";
    let after = backend.move_snapshot().map_err(|_| UNVERIFIED)?;
    let before = current.source;
    if after.workspace != current.expected_workspace
        || after.monitor != before.monitor
        || after.monitor_id != before.monitor_id
        || after.monitor_block != before.monitor_block
        || after.source.identity.address != before.source.identity.address
        || matches!(&current.destination, EmptyWorkspace::Present { layout } if layout != &after.layout)
    {
        return Err(UNVERIFIED);
    }
    // The old workspace had only the moved window. Verify that it is now
    // empty or has disappeared, including checking client membership.
    backend
        .empty_workspace(
            before.workspace,
            &before.monitor,
            before.monitor_id,
            after.workspace,
        )
        .map_err(|_| UNVERIFIED)?;
    Ok(current.expected_workspace)
}
