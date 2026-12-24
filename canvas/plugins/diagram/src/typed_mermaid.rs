//! Native Mermaid class diagrams and flat state machines. Unsupported syntax
//! is rejected rather than being silently flattened to generic boxes.
use super::mermaid::Direction;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const MAX_BYTES: usize = 256 * 1024;
const MAX_NODES: usize = 128;
const MAX_EDGES: usize = 256;
const MAX_MEMBERS: usize = 32;
const MAX_TEXT: usize = 256;
const START: &str = "@start";
const END: &str = "@end";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Class,
    State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeForm {
    Class,
    State,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    Solid,
    Arrow,
    Inheritance,
    Realization,
    Composition,
    Aggregation,
    Dependency,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TypedNode {
    pub id: String,
    pub label: String,
    pub form: NodeForm,
    pub members: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TypedEdge {
    pub from: String,
    pub to: String,
    pub label: String,
    pub relation: Relation,
    pub from_cardinality: String,
    pub to_cardinality: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TypedGraph {
    pub kind: Kind,
    pub direction: Direction,
    pub nodes: Vec<TypedNode>,
    pub edges: Vec<TypedEdge>,
}

fn err(line: usize, message: impl std::fmt::Display) -> String {
    format!("Line {line}: {message}")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 64
        && id.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && id.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        && !id.ends_with('-')
        && !id.contains("--")
        && !matches!(
            id,
            "class" | "namespace" | "direction" | "state" | "note" | "end" | "title"
                | "accTitle" | "accDescr" | "style" | "classDef" | "click" | "link"
                | "callback" | "cssClass" | "classDiagram" | "stateDiagram" | "stateDiagram-v2"
        )
}

fn direction(text: &str) -> Option<Direction> {
    match text.trim() {
        "TB" | "TD" => Some(Direction::TopDown),
        "BT" => Some(Direction::BottomUp),
        "LR" => Some(Direction::LeftRight),
        "RL" => Some(Direction::RightLeft),
        _ => None,
    }
}

fn keyword<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let next = s.strip_prefix(k)?;
    (next.is_empty() || next.starts_with(char::is_whitespace)).then(|| next.trim_start())
}

fn take_id(text: &str) -> Result<(&str, &str), &'static str> {
    let end = text
        .char_indices()
        .take_while(|&(idx, c)| {
            (c.is_alphanumeric() || matches!(c, '_' | '-')) && !text[idx..].starts_with("--")
        })
        .last()
        .map_or(0, |(idx, c)| idx + c.len_utf8());
    let id = &text[..end];
    if !valid_id(id) {
        return Err("expected a simple node ID");
    }
    Ok((id, text[end..].trim_start()))
}

fn take_quoted(text: &str) -> Result<(&str, &str), &'static str> {
    let contents = text.strip_prefix('"').ok_or("expected a quoted value")?;
    let end = contents.find('"').ok_or("unterminated quoted value")?;
    Ok((&contents[..end], contents[end + 1..].trim_start()))
}

fn numeric_entity(text: &str) -> Option<(char, usize)> {
    let text = text.strip_prefix('#')?;
    let end = text.bytes().take(8).position(|c| c == b';')?;
    let encoded = &text[..end];
    let ch = match encoded {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "apos" => '\'',
        "nbsp" => '\u{00a0}',
        digits if !digits.is_empty() && digits.bytes().all(|v| v.is_ascii_digit()) => {
            char::from_u32(digits.parse().ok()?)?
        }
        _ => return None,
    };
    Some((ch, end + 2))
}

/// This codec treats all labels and members as text, never Mermaid HTML.
fn checked_text(text: &str) -> Result<String, &'static str> {
    let mut rest = text.trim();
    let looks_like_html = rest.rfind('>').is_some_and(|end| {
        rest[..end].match_indices('<').any(|(i, _)| {
            rest[i + 1..].chars().next().is_some_and(|c| {
                c.is_alphabetic() || matches!(c, '/' | '!' | '?')
            })
        })
    });
    if looks_like_html || rest.contains('`') || rest.contains("<<") {
        return Err("rich labels, annotations and directives are not supported");
    }
    let mut out = String::new();
    let mut size = 0;
    while let Some(c) = rest.chars().next() {
        let (c, used) = numeric_entity(rest).unwrap_or((c, c.len_utf8()));
        if c.is_control() {
            return Err("control characters are not supported in labels");
        }
        size += 1;
        if size > MAX_TEXT {
            return Err("text exceeds 256 characters");
        }
        out.push(c);
        rest = &rest[used..];
    }
    Ok(out)
}

fn cardinality(text: &str) -> Result<String, &'static str> {
    let value = checked_text(text)?;
    if value.chars().count() > 24
        || !value.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '*' | 'n' | 'N' | 'm' | 'M' | ' '))
    {
        return Err("unsupported relationship multiplicity");
    }
    Ok(value)
}

/// Split statements without treating a quoted string or Mermaid entity as
/// syntax. Body members are parsed separately, not mistaken for directives.
fn statements(mut line: &str) -> Result<Vec<&str>, &'static str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut pos = 0;
    while pos < line.len() {
        let rest = &line[pos..];
        if let Some((_, used)) = numeric_entity(rest) {
            pos += used;
            continue;
        }
        let ch = rest.chars().next().expect("nonempty slice");
        if ch == '"' {
            quoted = !quoted;
        } else if ch == ';' && !quoted {
            parts.push(line[..pos].trim());
            line = &line[pos + 1..];
            pos = 0;
            continue;
        }
        pos += ch.len_utf8();
    }
    if quoted {
        return Err("unterminated quoted value");
    }
    parts.push(line.trim());
    Ok(parts)
}

struct Builder {
    g: TypedGraph,
    ids: BTreeMap<String, usize>,
    descriptions: BTreeSet<String>,
    active_class: Option<String>,
    saw_direction: bool,
}

impl Builder {
    fn new(kind: Kind) -> Self {
        Self {
            g: TypedGraph { kind, direction: Direction::TopDown, nodes: vec![], edges: vec![] },
            ids: BTreeMap::new(),
            descriptions: BTreeSet::new(),
            active_class: None,
            saw_direction: false,
        }
    }

    fn ensure(&mut self, id: &str, form: NodeForm) -> Result<usize, &'static str> {
        if let Some(index) = self.ids.get(id) {
            return Ok(*index);
        }
        if self.g.nodes.len() >= MAX_NODES {
            return Err("diagram exceeds 128 nodes");
        }
        let label = if matches!(form, NodeForm::Start | NodeForm::End) { "" } else { id };
        let idx = self.g.nodes.len();
        self.g.nodes.push(TypedNode { id: id.into(), label: label.into(), form, members: vec![] });
        self.ids.insert(id.into(), idx);
        Ok(idx)
    }

    fn describe(&mut self, id: &str, form: NodeForm, label: &str) -> Result<(), &'static str> {
        let index = self.ensure(id, form)?;
        if !self.descriptions.insert(id.into()) {
            return Err("multiple descriptions for the same node are not supported");
        }
        self.g.nodes[index].label = checked_text(label)?;
        Ok(())
    }

    fn member(&mut self, id: &str, text: &str) -> Result<(), &'static str> {
        if text.contains(['{', '}', '"']) {
            return Err("nested class syntax is not supported");
        }
        let value = checked_text(text)?;
        if value.is_empty() {
            return Err("expected a class member");
        }
        let index = self.ensure(id, NodeForm::Class)?;
        let members = &mut self.g.nodes[index].members;
        if members.len() >= MAX_MEMBERS {
            return Err("class exceeds 32 members");
        }
        members.push(value);
        Ok(())
    }

    fn push_edge(&mut self, edge: TypedEdge) -> Result<(), &'static str> {
        if self.g.edges.len() >= MAX_EDGES {
            return Err("diagram exceeds 256 relationships");
        }
        self.g.edges.push(edge);
        Ok(())
    }

    fn parse_class(&mut self, s: &str) -> Result<(), &'static str> {
        if let Some(id) = self.active_class.take() {
            let (member, closed) = s.strip_suffix('}').map_or((s, false), |m| (m.trim(), true));
            if !member.is_empty() {
                self.member(&id, member)?;
            }
            if !closed {
                self.active_class = Some(id);
            }
            return Ok(());
        }
        if let Some(content) = keyword(s, "class") {
            let (id, mut tail) = take_id(content)?;
            self.ensure(id, NodeForm::Class)?;
            if let Some(inner) = tail.strip_prefix('[') {
                let (label, rest) = take_quoted(inner.trim_start())?;
                tail = rest.strip_prefix(']').ok_or("missing ] after class label")?.trim_start();
                self.describe(id, NodeForm::Class, label)?;
            }
            if tail.is_empty() {
                return Ok(());
            }
            if let Some(members) = tail.strip_prefix('{') {
                self.active_class = Some(id.into());
                if !members.trim().is_empty() {
                    self.parse_class(members.trim())?;
                }
                return Ok(());
            }
            return Err("expected a class declaration or member block");
        }
        let (left, mut tail) = take_id(s)?;
        if let Some(member) = tail.strip_prefix(':') {
            return self.member(left, member);
        }
        let mut left_cardinality = String::new();
        if tail.starts_with('"') {
            let (label, rest) = take_quoted(tail)?;
            left_cardinality = cardinality(label)?;
            tail = rest;
        }
        let (relation, reversed, mut tail) = operator(tail).ok_or("unsupported class relationship or directive")?;
        let mut right_cardinality = String::new();
        if tail.starts_with('"') {
            let (label, rest) = take_quoted(tail)?;
            right_cardinality = cardinality(label)?;
            tail = rest;
        }
        let (right, tail) = take_id(tail)?;
        let label = edge_label(tail)?;
        self.ensure(left, NodeForm::Class)?;
        self.ensure(right, NodeForm::Class)?;
        let (from, to, from_cardinality, to_cardinality) = if reversed {
            (right, left, right_cardinality, left_cardinality)
        } else {
            (left, right, left_cardinality, right_cardinality)
        };
        self.push_edge(TypedEdge { from: from.into(), to: to.into(), relation, label, from_cardinality, to_cardinality })
    }

    fn parse_state(&mut self, s: &str) -> Result<(), &'static str> {
        if let Some(content) = keyword(s, "state") {
            if content.starts_with('"') {
                let (label, rest) = take_quoted(content)?;
                let rest = keyword(rest, "as").ok_or("expected as after state description")?;
                let (id, tail) = take_id(rest)?;
                if !tail.is_empty() {
                    return Err("only flat states are supported");
                }
                return self.describe(id, NodeForm::State, label);
            }
            let (id, tail) = take_id(content)?;
            if !tail.is_empty() {
                return Err("only flat states are supported");
            }
            self.ensure(id, NodeForm::State)?;
            return Ok(());
        }
        let (left, tail) = state_endpoint(s, true)?;
        if let Some(rest) = tail.strip_prefix("-->") {
            let (right, tail) = state_endpoint(rest.trim_start(), false)?;
            if left.1 == NodeForm::Start && right.1 == NodeForm::End {
                return Err("a start-to-end transition requires an intervening state");
            }
            self.ensure(left.0, left.1)?;
            self.ensure(right.0, right.1)?;
            return self.push_edge(TypedEdge {
                from: left.0.into(),
                to: right.0.into(),
                relation: Relation::Arrow,
                label: edge_label(tail)?,
                from_cardinality: String::new(),
                to_cardinality: String::new(),
            });
        }
        if left.1 != NodeForm::State {
            return Err("a start or end marker must be on a transition");
        }
        if let Some(label) = tail.strip_prefix(':') {
            return self.describe(left.0, left.1, label);
        }
        if !tail.is_empty() {
            return Err("unsupported state syntax (only flat states and transitions are supported)");
        }
        self.ensure(left.0, left.1)?;
        Ok(())
    }

    fn statement(&mut self, s: &str) -> Result<(), &'static str> {
        if s.is_empty() {
            return Ok(());
        }
        if self.active_class.is_none() {
            if let Some(value) = keyword(s, "direction") {
                if self.saw_direction {
                    return Err("multiple layout directions are not supported");
                }
                self.g.direction = direction(value).ok_or("direction must be TB, TD, BT, LR, or RL")?;
                self.saw_direction = true;
                return Ok(());
            }
        }
        match self.g.kind {
            Kind::Class => self.parse_class(s),
            Kind::State => self.parse_state(s),
        }
    }
}

fn state_endpoint(s: &str, left: bool) -> Result<((&str, NodeForm), &str), &'static str> {
    if let Some(tail) = s.strip_prefix("[*]") {
        return Ok((if left { (START, NodeForm::Start) } else { (END, NodeForm::End) }, tail.trim_start()));
    }
    let (id, tail) = take_id(s)?;
    Ok(((id, NodeForm::State), tail))
}

fn edge_label(tail: &str) -> Result<String, &'static str> {
    if tail.is_empty() {
        Ok(String::new())
    } else if let Some(label) = tail.strip_prefix(':') {
        checked_text(label)
    } else {
        Err("expected a label after : or the end of the relationship")
    }
}

fn operator(s: &str) -> Option<(Relation, bool, &str)> {
    use Relation::*;
    [("<|--", Inheritance, true), ("--|>", Inheritance, false),
     ("<|..", Realization, true), ("..|>", Realization, false),
     ("*--", Composition, true), ("--*", Composition, false),
     ("o--", Aggregation, true), ("--o", Aggregation, false),
     ("<--", Arrow, true), ("-->", Arrow, false),
     ("<..", Dependency, true), ("..>", Dependency, false),
     ("--", Solid, false)]
        .iter()
        .find_map(|&(op, relation, reversed)| s.strip_prefix(op).map(|r| (relation, reversed, r.trim_start())))
}

pub(crate) fn parse(text: &str) -> Result<Option<TypedGraph>, String> {
    if text.len() > MAX_BYTES {
        return Err("Mermaid source exceeds 256 KiB".into());
    }
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().enumerate().peekable();
    while lines.peek().is_some_and(|(_, s)| s.trim().is_empty() || (s.trim().starts_with("%%") && !s.trim().starts_with("%%{"))) {
        lines.next();
    }
    let fenced = lines.peek().is_some_and(|(_, s)| matches!(s.trim(), "```mermaid" | "```"));
    if fenced {
        lines.next();
    }
    let mut builder = None;
    let mut closed = false;
    let mut last_line = 1;
    for (number, raw) in lines {
        last_line = number + 1;
        let s = raw.trim();
        if closed {
            if !s.is_empty() {
                return Err(err(last_line, "unexpected text after Mermaid code fence"));
            }
            continue;
        }
        if s.starts_with("%%{") {
            return Err(err(last_line, "Mermaid directives are not supported"));
        }
        if s.is_empty() || s.starts_with("%%") {
            continue;
        }
        if s == "```" && fenced {
            closed = true;
            continue;
        }
        if builder.is_none() {
            // Only claim a typed header. The flowchart codec handles all
            // other diagram types and their header diagnostics.
            let (header, after) = s.split_once(';').unwrap_or((s, ""));
            let key = header.split_whitespace().next().unwrap_or("");
            let kind = match key {
                "classDiagram" => Kind::Class,
                "stateDiagram" | "stateDiagram-v2" => Kind::State,
                _ => return Ok(None),
            };
            if header.trim() != key {
                return Err(err(last_line, "unexpected text after diagram header"));
            }
            builder = Some(Builder::new(kind));
            for statement in statements(after).map_err(|e| err(last_line, e))? {
                builder.as_mut().expect("created above").statement(statement).map_err(|e| err(last_line, e))?;
            }
            continue;
        }
        for statement in statements(s).map_err(|e| err(last_line, e))? {
            builder.as_mut().expect("created at header").statement(statement).map_err(|e| err(last_line, e))?;
        }
    }
    let Some(b) = builder else { return Ok(None); };
    if fenced && !closed {
        return Err(err(last_line, "Mermaid code fence is not closed"));
    }
    if b.active_class.is_some() {
        return Err(err(last_line, "class member block is not closed"));
    }
    if b.g.nodes.is_empty() {
        return Err(err(last_line, "diagram has no nodes"));
    }
    Ok(Some(b.g))
}

fn escape(s: &str) -> String {
    let mut output = String::new();
    for c in s.chars() {
        if matches!(c, '"' | ';' | '<' | '>' | '&' | '`' | '%' | '[' | ']' | '{' | '}') || c.is_control() {
            let cp = if c.is_control() { u32::from('�') } else { u32::from(c) };
            let _ = write!(output, "#{cp};");
        } else {
            // Keep protected UML members (#name) and ordinary hashtags, but
            // encode # if it introduces Mermaid's entity syntax.
            output.push(c);
        }
    }
    output
}

fn escaped(s: &str) -> String {
    let mut out = String::new();
    let mut start = 0;
    for (idx, c) in s.char_indices() {
        if c == '#' && numeric_entity(&s[idx..]).is_some() {
            out.push_str(&escape(&s[start..idx]));
            out.push_str("#35;");
            start = idx + 1;
        }
    }
    out.push_str(&escape(&s[start..]));
    out
}

pub(crate) fn write(g: &TypedGraph) -> String {
    let header = match g.kind { Kind::Class => "classDiagram", Kind::State => "stateDiagram-v2" };
    let direction = match g.direction {
        Direction::TopDown => "TB", Direction::BottomUp => "BT",
        Direction::LeftRight => "LR", Direction::RightLeft => "RL",
    };
    let mut out = format!("{header}\n    direction {direction}\n");
    let mut ids = BTreeMap::new();
    let mut used: BTreeSet<_> = g.nodes.iter().filter(|n| valid_id(&n.id)).map(|n| n.id.clone()).collect();
    let mut serial = 1;
    for n in &g.nodes {
        if g.kind == Kind::State && matches!(n.form, NodeForm::Start | NodeForm::End) {
            ids.insert(n.id.as_str(), "[*]".to_string());
            continue;
        }
        let id = if valid_id(&n.id) { n.id.clone() } else { loop {
            let id = format!("n{serial}");
            serial += 1;
            if used.insert(id.clone()) { break id; }
        }};
        let label = escaped(&n.label);
        match g.kind {
            Kind::Class => {
                if n.label == id || n.label.is_empty() { let _ = writeln!(out, "    class {id}"); }
                else { let _ = writeln!(out, "    class {id}[\"{label}\"]"); }
                for member in &n.members {
                    let _ = writeln!(out, "    {id} : {}", escaped(member));
                }
            },
            Kind::State => {
                if n.label == id || n.label.is_empty() { let _ = writeln!(out, "    {id}"); }
                else { let _ = writeln!(out, "    state \"{label}\" as {id}"); }
            },
        }
        ids.insert(n.id.as_str(), id);
    }
    for e in &g.edges {
        let (Some(a), Some(b)) = (ids.get(e.from.as_str()), ids.get(e.to.as_str())) else { continue; };
        let op = if g.kind == Kind::State { "-->" } else { match e.relation {
            Relation::Solid => "--", Relation::Arrow => "-->",
            Relation::Inheritance => "--|>", Relation::Realization => "..|>",
            Relation::Composition => "--*", Relation::Aggregation => "--o", Relation::Dependency => "..>",
        }};
        let _ = write!(out, "    {a} ");
        if g.kind == Kind::Class && !e.from_cardinality.is_empty() {
            let _ = write!(out, "\"{}\" ", escaped(&e.from_cardinality));
        }
        let _ = write!(out, "{op} ");
        if g.kind == Kind::Class && !e.to_cardinality.is_empty() {
            let _ = write!(out, "\"{}\" ", escaped(&e.to_cardinality));
        }
        out.push_str(b);
        if !e.label.is_empty() {
            let _ = write!(out, " : {}", escaped(&e.label));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(source: &str) -> TypedGraph {
        parse(source).unwrap().unwrap()
    }

    #[test]
    fn class_preserves_members_labels_multiplicity_and_marker_orientation() {
        let g = graph(r#"classDiagram
direction LR
class Cart["Shopping cart"] {
    -List~Item~ items
    +add(Item item) bool
}
Item : #String sku
Cart "1" *-- "0..*" Item : contains
Product <|-- Item
Item ..|> Billable : implements
Cart "1" --o "1" Checkout
Item <.. Receipt
Checkout <-- Customer
Item -- Receipt : related
"#);
        assert_eq!(g.kind, Kind::Class);
        assert_eq!(g.direction, Direction::LeftRight);
        assert_eq!(
            g.nodes[0],
            TypedNode {
                id: "Cart".into(),
                label: "Shopping cart".into(),
                form: NodeForm::Class,
                members: vec!["-List~Item~ items".into(), "+add(Item item) bool".into()],
            }
        );
        assert_eq!(g.nodes[1].members, ["#String sku"]);
        assert_eq!(
            g.edges[0],
            TypedEdge {
                from: "Item".into(),
                to: "Cart".into(),
                label: "contains".into(),
                relation: Relation::Composition,
                from_cardinality: "0..*".into(),
                to_cardinality: "1".into(),
            }
        );
        assert_eq!(
            g.edges.iter().map(|e| e.relation).collect::<Vec<_>>(),
            [Relation::Composition, Relation::Inheritance, Relation::Realization,
             Relation::Aggregation, Relation::Dependency, Relation::Arrow, Relation::Solid]
        );
        assert!(write(&g).contains("Item \"0..*\" --* \"1\" Cart : contains"));
        assert_eq!(graph(&write(&g)), g);
    }

    #[test]
    fn state_has_distinct_markers_and_preserves_labels() {
        let source = r#"```mermaid
%% A small state machine.
stateDiagram
    direction RL
    [*] --> Draft
    state "Ready for review" as Reviewing
    Draft-->Reviewing : submit
    Reviewing --> Published : approved
    Reviewing --> Draft : retry [attempts < 3]
    Published : Live
    Published-->[*]
```"#;
        let g = graph(source);
        assert_eq!(g.kind, Kind::State);
        assert_eq!(g.direction, Direction::RightLeft);
        assert_eq!(g.nodes.iter().find(|n| n.id == START).unwrap().form, NodeForm::Start);
        assert_eq!(g.nodes.iter().find(|n| n.id == END).unwrap().form, NodeForm::End);
        let out = write(&g);
        assert!(out.starts_with("stateDiagram-v2\n"));
        assert!(out.contains("state \"Ready for review\" as Reviewing"));
        assert!(out.contains("[*] --> Draft"));
        assert!(out.contains("Published --> [*]"));
        let mut actual = graph(&out);
        let mut expected = g;
        actual.nodes.sort_by(|a,b| a.id.cmp(&b.id));
        expected.nodes.sort_by(|a,b| a.id.cmp(&b.id));
        assert_eq!(actual, expected);
    }

    #[test]
    fn unsupported_syntax_is_rejected_at_its_line() {
        let bad = [
            ("classDiagram\nnamespace Group {", 2),
            ("classDiagram\nA <|--|> B", 2),
            ("classDiagram\nA .. B", 2),
            ("classDiagram\nclass A {\n<<interface>>\n}", 3),
            ("stateDiagram-v2\nstate Composite {\n A --> B\n}", 2),
            ("stateDiagram-v2\nA --> B\n note right of B", 3),
            ("stateDiagram-v2\n[*]", 2),
            ("stateDiagram-v2\nA : one\nA : two", 3),
            ("stateDiagram\n%%{init: \"test\"}%%", 2),
        ];
        for (src, line) in bad {
            let error = parse(src).unwrap_err();
            assert!(error.starts_with(&format!("Line {line}:")), "{error}: {src}");
        }
        assert!(parse("flowchart LR\nA --> B").unwrap().is_none());
        assert!(parse("sequenceDiagram\nA ->> B : Hi").unwrap().is_none());
    }

    #[test]
    fn bounds_are_checked_before_publishing_a_graph() {
        let mut nodes = "classDiagram\n".to_string();
        for i in 0..=MAX_NODES { let _ = writeln!(nodes, "class a{i}"); }
        assert!(parse(&nodes).unwrap_err().contains("exceeds 128 nodes"));
        let mut edges = "stateDiagram-v2\n".to_string();
        for _ in 0..=MAX_EDGES { edges.push_str("a --> b\n"); }
        assert!(parse(&edges).unwrap_err().contains("exceeds 256"));
        let members = format!("classDiagram\nclass A {{\n{}}}\n", "+work()\n".repeat(MAX_MEMBERS+1));
        assert!(parse(&members).unwrap_err().contains("32 members"));
    }

    #[test]
    fn generated_labels_cannot_add_mermaid_statements() {
        let mut g = graph("classDiagram; class A; A --> B");
        g.nodes[0].label = "Crème \"this\"; #quot; <a href=x>test</a>".into();
        g.edges[0].label = "review; %% comment or #60;".into();
        let exported = write(&g);
        assert!(!exported.contains("<a"));
        assert_eq!(graph(&exported), g);
    }
}
