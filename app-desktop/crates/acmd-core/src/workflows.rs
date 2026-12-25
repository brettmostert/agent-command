//! The questions asked before something is renamed, archived, deleted or
//! resumed.

use crate::archive::Prompt;
use crate::moves::{MoveTo, Picked};
use crate::resume::ResumeTarget;
use crate::unarchive::Unarchive;

/// Confirmation or single-field prompt dialog state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmDialog {
    /// Renames sessions. The daemon numbers several, in order.
    RenameSessions {
        ids: Vec<String>,
        current_name: String,
    },
    /// Asks for a new name for something unarchived, whose own is taken.
    UnarchiveAs(Unarchive),
    /// Archives sessions and groups.
    ArchivePicked {
        picked: Picked,
        prompt: Prompt,
    },
    PurgeSession {
        id: String,
        name: String,
    },
    ClearArchive {
        prompt: Prompt,
    },
    DeleteGroup {
        id: String,
        host: Option<String>,
        prompt: Prompt,
    },
    /// Moves sessions out of a fan-out, which they can't go back into.
    LeaveFanOut {
        picked: Picked,
        to: MoveTo,
        prompt: Prompt,
    },
    ArchiveWorkspace {
        id: String,
        host: Option<String>,
        prompt: Prompt,
    },
    /// The agent says the session is still running somewhere.
    ResumeLiveSession {
        target: ResumeTarget,
        harness: String,
    },
    DeleteJob {
        id: String,
        name: String,
    },
    /// Leaves a job whose edits aren't saved.
    DiscardJobEdits(crate::JobStep),
    RemoveHarness {
        id: String,
        prompt: Prompt,
    },
    /// Changes Settings → Remote in a way that cuts other machines off.
    Remote {
        act: RemoteAct,
        prompt: Prompt,
    },
}

/// What a question in Settings → Remote is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteAct {
    /// A known host, by name.
    RemoveHost(String),
    /// An authorized client, by fingerprint.
    RevokeClient(String),
    /// Makes this machine a new identity.
    NewIdentity,
    TailscaleSignOut,
}

impl RemoteAct {
    /// What the button that does it says.
    #[must_use]
    pub const fn verb(&self) -> &'static str {
        match self {
            Self::RemoveHost(_) => "Remove",
            Self::RevokeClient(_) => "Revoke",
            Self::NewIdentity => "Make a New Identity",
            Self::TailscaleSignOut => "Sign Out",
        }
    }
}
