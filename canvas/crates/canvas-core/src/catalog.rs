//! How a plugin's tools appear to people. The document, history and tool
//! behavior never read any of this, and a tool works without an entry here.
use crate::ToolGroup;
use canvas_input::Binding;
use phenix_plugin::Contribution;

/// One plugin's entry in the tool catalog. The order of the plugin list decides
/// the order between plugins, and `tools` the order within one.
#[derive(Default)]
pub struct ToolCatalog {
    /// The plugin's ID.
    pub id: &'static str,
    /// Display order, simplest tool first. Tools left out follow by ID.
    pub tools: &'static [&'static str],
    /// Registered tools that are not offered yet. Their objects still open.
    pub deferred: &'static [&'static str],
    /// Tools Matthis accepted. Automated tests never grant this.
    /// See docs/user-test.md.
    pub approved: &'static [&'static str],
    /// Tools in the dock until someone changes their shortcuts.
    pub pinned: &'static [&'static str],
    /// Names for the tool library, where the tool's own label is unclear alone.
    pub library_labels: &'static [(&'static str, &'static str)],
    pub families: &'static [ToolFamily],
    /// Tool groups to show as modes of one shared group.
    pub modes: &'static [GroupMode],
    /// Group IDs with a shorter name for tight places.
    pub compact_labels: &'static [(&'static str, &'static str)],
    /// Initial shortcuts and device bindings.
    pub bindings: Vec<Binding>,
}
impl Contribution for ToolCatalog {
    const KIND: &'static str = "canvas.tool-catalog";
    fn id(&self) -> &str { self.id }
}

/// Variants of one tool. The first member stands for the family.
pub struct ToolFamily {
    pub id: &'static str,
    pub label: &'static str,
    pub selector: &'static str,
    pub members: &'static [(&'static str, &'static str)],
    /// Settings with the same meaning in every variant. They follow a switch;
    /// each variant keeps its own state for the others.
    pub shared_parameters: &'static [&'static str],
    /// Independent choices that lead from one variant to another.
    pub axes: fn(&str) -> Vec<PresetAxis>,
    pub sides: fn(&str) -> Option<SideVariant>,
}
pub fn no_axes(_: &str) -> Vec<PresetAxis> { vec![] }
pub fn no_sides(_: &str) -> Option<SideVariant> { None }

/// Controls are orthogonal: each route keeps the other properties unchanged.
pub struct PresetAxis {
    pub key: &'static str,
    pub label: &'static str,
    /// Label, target tool, and the tool that lends its icon.
    pub options: [(&'static str, &'static str, &'static str); 2],
}

/// How a variant takes part in choosing a side count, without offering the
/// same shape twice. An alias keeps its tool ID but is not in the selector.
pub struct SideVariant {
    pub sides: [u8; 2],
    pub limits: [u8; 2],
    pub alias_for: Option<&'static str>,
    pub default_fallback: Option<&'static str>,
    pub side_fallbacks: &'static [(u8, &'static str)],
}

pub struct GroupMode {
    /// The group ID that the tools declare.
    pub group: &'static str,
    pub shown_as: ToolGroup,
    pub mode: &'static str,
}

impl crate::Contributions {
    /// Every offered tool in catalog order. Tools without an entry come last, by ID.
    pub fn catalog_tools(&self) -> Vec<&dyn crate::Tool> {
        let listed: Vec<&str> = self.catalogs().flat_map(|c| c.tools.iter().copied()).collect();
        let mut tools: Vec<_> = self.tools().collect();
        tools.sort_by_key(|tool| {
            (listed.iter().position(|id| *id == tool.id()).unwrap_or(usize::MAX), tool.id())
        });
        tools
    }
    /// Leave out tools that their plugin does not offer yet, keeping their objects.
    pub fn without_deferred(self) -> Self {
        let deferred: Vec<&str> = self.catalogs().flat_map(|c| c.deferred.iter().copied()).collect();
        self.restrict_tools(|id| !deferred.contains(&id))
    }
    pub fn pinned_tools(&self) -> Vec<&'static str> {
        self.catalogs().flat_map(|c| c.pinned.iter().copied()).filter(|id| self.tool(id).is_some()).collect()
    }
    pub fn is_approved(&self, tool: &str) -> bool {
        self.catalogs().any(|c| c.approved.contains(&tool))
    }
    pub fn library_label(&self, tool: &str) -> Option<&'static str> {
        self.catalogs().flat_map(|c| c.library_labels).find(|(id, _)| *id == tool).map(|(_, label)| *label)
    }
    pub fn tool_family(&self, tool: &str) -> Option<(&'static ToolFamily, &'static str)> {
        self.catalogs().flat_map(|c| c.families).find_map(|family| {
            family.members.iter().find(|(id, _)| *id == tool).map(|(_, label)| (family, *label))
        })
    }
    pub fn group_mode(&self, group: &str) -> Option<&'static GroupMode> {
        self.catalogs().flat_map(|c| c.modes).find(|mode| mode.group == group)
    }
    pub fn compact_label(&self, group: &str) -> Option<&'static str> {
        self.catalogs().flat_map(|c| c.compact_labels).find(|(id, _)| *id == group).map(|(_, label)| *label)
    }
    /// The application's own bindings, then those of each plugin.
    pub fn input_profile(&self) -> Vec<Binding> {
        canvas_input::application_bindings().into_iter()
            .chain(self.catalogs().flat_map(|c| c.bindings.iter().cloned())).collect()
    }
}
