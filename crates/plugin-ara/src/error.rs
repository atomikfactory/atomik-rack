//! The errors of the host side of ARA.

use crate::graph::GraphError;
use std::fmt;

/// Why a call of the host core failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AraError {
    /// The plug-in's factory or document controller cannot be used (a short table, a missing
    /// function, a generation this host does not speak, a refusal to create the controller).
    Refused(String),
    /// The edits would break the interface: nothing was sent to the plug-in.
    Graph(GraphError),
    /// The plug-in refused or failed a call. After a failure inside an edit cycle the document
    /// is [`AraError::Failed`] for good: the plug-in and the host no longer agree on the graph.
    Plugin(String),
    /// The document is unusable after an earlier failure; the text is the first failure.
    Failed(String),
    /// Instances bound to the document are still alive: the document controller must outlive
    /// every one of them.
    InstancesAlive(usize),
    /// The call names an object the document does not hold, or one in a state that does not
    /// allow it.
    Invalid(String),
    /// The plug-in does not implement what was asked (an optional function).
    Unsupported(&'static str),
    /// The archive was written by a plug-in whose archive id this one neither has nor lists as
    /// one it can read: nothing was sent to the plug-in.
    ArchiveId(String),
    /// The plug-in's process is gone; the text says why. Every later call fails the same way.
    Lost(String),
}

impl fmt::Display for AraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AraError::Refused(t) => write!(f, "the ARA plug-in cannot be used: {t}"),
            AraError::Graph(e) => write!(f, "the ARA edits are not valid: {e}"),
            AraError::Plugin(t) => write!(f, "the ARA plug-in failed: {t}"),
            AraError::Failed(t) => write!(f, "the ARA document failed earlier: {t}"),
            AraError::InstancesAlive(n) => {
                write!(
                    f,
                    "{n} plug-in instances are still bound to the ARA document"
                )
            }
            AraError::Invalid(t) => write!(f, "invalid ARA call: {t}"),
            AraError::Unsupported(t) => write!(f, "the ARA plug-in does not implement {t}"),
            AraError::Lost(t) => write!(f, "the ARA plug-in's process is gone: {t}"),
            AraError::ArchiveId(id) => write!(
                f,
                "the ARA plug-in cannot read an archive of kind {id}: it is neither its own \
                 archive id nor one it lists as readable"
            ),
        }
    }
}

impl std::error::Error for AraError {}

impl From<GraphError> for AraError {
    fn from(e: GraphError) -> Self {
        AraError::Graph(e)
    }
}
