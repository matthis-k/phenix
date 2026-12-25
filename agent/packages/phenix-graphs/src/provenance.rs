//! Which contribution declared a component.
use std::sync::Arc;

/// Identifies one contribution to a network. Cloning keeps the identity, and
/// `default` makes a new one. It is provenance, not a permission.
#[derive(Clone, Debug, Default)]
pub struct GraphOrigin(Arc<()>);

impl PartialEq for GraphOrigin {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for GraphOrigin {}
